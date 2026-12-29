//! `EngineHost`: the [`NativeHost`] that maps the 265 script natives onto the [`World`].
//!
//! `Record*` natives only return success here: the VM turns them into [`Sequence`]s that
//! [`super::player`] plays. Every native is modelled or is a decoded Game.exe no-op (`notes/script-runtime.md`
//! § Native coverage).

use super::world::{Arrival, Entity, EntityKind, LocationKind, Movement, Objective, World, handle, tag, unhandle};
use crate::campaign::{PRODUCTION_SECTOR_COUNT, same_pc};
use crate::save::codec::{BinReader, BinWriter, Part, part};
use anyhow::Result;
use rhvm::{ArgKind, HostError, NativeArg, NativeHost, NestedCall, RecordedAction, Sequence, Value, VmError, native_sig};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

/// A queued `ProcessMessage(msg, a1, a2)` call. `target` = entity index, `None` = StartUp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Message {
    pub target: Option<usize>,
    pub msg: i32,
    pub a1: i32,
    pub a2: i32,
}

/// Popups, speech and objectives for the UI (ids are mission text indices, `notes/script-runtime.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiEvent {
    /// Hint popup; blocks a sequence until closed.
    Popup { text: i32 },
    Speech { speaker: Option<usize>, text: i32 },
    Dialog { text: i32 },
    ObjectiveAdded { text: i32, primary: bool },
    ObjectiveDone { text: i32 },
}

/// Scene changes requested by natives; [`super::ScriptRuntime`] applies them after each tick.
#[derive(Debug, Clone, PartialEq)]
pub enum WorldOp {
    /// `ActivatePatch` / `DeactivatePatch` (#145/#146): the call, not its result.
    Patch { patch: usize, active: bool },
    PatchAnim { patch: usize, active: bool },
    PatchFlagC { patch: usize, value: bool },
    Door { gate: usize, open: bool },
    /// Status 0..3 (3 = read).
    ScrollStatus { scroll: usize, status: u8 },
    Noise { pos: (f32, f32), area: i16, layer: u16, radius: f32 },
    Stare { entity: usize, at: (f32, f32), ticks: u64 },
    AlertPath { entity: usize },
    Pain { entity: usize, health: u16, ko: u16 },
    /// The character's current order ends (`0x46bcb0(8)`): a walk stops where it is.
    AbortOrder { entity: usize },
    /// `SetActorLocation(actor, point)` (#96, `0x5718d0`): the mover jumps to `pos` with the location's walk area
    /// (GULP index, `-1` = none) and layer; its order goes on from there.
    Place { entity: usize, pos: (f32, f32), area: i16, layer: u16 },
    /// `PutActorInBuilding(actor, building)` (#156, `0x5781f0`).
    House { entity: usize, building: usize },
    /// `CAVE` tenant of the mission file, who starts inside his house.
    Tenant { entity: usize, building: usize },
    /// `UnlockAI` (#135 / #53) ends with the event that sends an NPC back on duty (`0x418c31`).
    Unlocked { entity: usize },
}

/// Sound requests of scripts for `crate::audio`; `usize` = LOUD source index (`FUN_005b4e00`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SoundEvent {
    Play(usize),
    Stop(usize),
    Destroy(usize),
    StopAll,
    RestartAmbient,
    /// 0xc0 = scroll taken.
    Effect { id: u32, pos: Option<(f32, f32)> },
    /// `FUN_005a88e0(n)`: `Jingle_0(n+1).wav`.
    Jingle(u8),
}

#[derive(Debug, Clone, Default)]
pub struct CameraState {
    /// `None` until a script touches the camera.
    pub pos: Option<(f32, f32)>,
    /// Destination and pixels per tick.
    pub moving: Option<((f32, f32), f32)>,
    /// Entity the camera follows.
    pub lock: Option<usize>,
    pub zoom: Option<f32>,
    /// Number of instant moves so far.
    pub jumps: u32,
    /// Speed table index (`engine+0x45b4`) of an accelerating scroll, see [`scroll_ramp`].
    pub ramp: Option<u8>,
    /// Number of the last camera step.
    pub serial: u32,
}

/// `CreateRepulsivePoint` (#224).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RepulsivePoint {
    pub pos: (f32, f32),
    pub radius: f32,
    pub strength: f32,
    pub kind: i32,
}

/// Result of `CheckVictoryCondition` (1 victory, 2 defeat).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    Victory,
    Defeat,
}

/// What follows the victory flag (`game+0x4a50`) **[bin]**: `FUN_004e3220(show)` sets it and
/// `+0x4a51 = show`. With `show` the level tick `FUN_004c6ef0` asks "leave now?" (`TEXT 0xf443b[0xeb]`) as
/// soon as no PC is held (`FUN_004e3cd0`); without (`0x4e3235`, ambush / tactical missions) it only enables the
/// HUD's leave button (`+0x27d0`, `BTTN 0x119`). The question disables that button while open and
/// enables it when it closes (`0x5367de` / `0x536975`); the button asks it again (`0x510ac9`). "Yes" posts
/// message `0x2a` → `FUN_004e3260` (`0x4dcd0a`), which counts any later end as won.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VictoryGate {
    /// `FUN_004e3220` ran.
    pub reached: bool,
    /// `+0x4a51`.
    pub ask: bool,
    /// The question is open (modal).
    pub prompt: bool,
    /// The leave button (flag `+0x3558`) is enabled.
    pub leave_button: bool,
    /// "Yes": the mission ends as won.
    pub leave: bool,
    /// Script result 2 after the flag (`0x4c7201` → `FUN_004e3260`).
    pub end: bool,
}

impl VictoryGate {
    /// `FUN_004e3220(show)`: once per mission.
    pub fn reach(&mut self, show: bool) {
        if !std::mem::replace(&mut self.reached, true) {
            *(if show { &mut self.ask } else { &mut self.leave_button }) = true;
        }
    }

    /// Level tick (`0x4c6fbe`): opens the pending question; returns whether it opened.
    pub fn open_pending(&mut self, pc_held: bool) -> bool {
        let open = self.ask && !pc_held && !self.prompt;
        if open {
            (self.ask, self.prompt, self.leave_button) = (false, true, false);
        }
        open
    }

    /// The leave button was clicked (`0x510a8b`); returns whether the question opened.
    pub fn press_leave(&mut self) -> bool {
        let open = self.leave_button && !self.prompt;
        if open {
            (self.prompt, self.leave_button) = (true, false);
        }
        open
    }

    pub fn answer(&mut self, yes: bool) {
        if self.prompt {
            (self.prompt, self.leave_button) = (false, true);
            self.leave |= yes;
        }
    }
}

/// A bout between a PC and the camp's combat trainer (`sherwood.scb` `MakeRandomSwordTraining`:
/// `RecordAction(pc, 5, trainer)`, ended by action 6). Element `0x32` puts both in the sword stance
/// (order 54), whose tick `FUN_0047dc00` alternates turns: PC low strike 59 / 60, then duck 61 / 62, soldier
/// strike 67..75 (`FUN_00485240`); nobody is hurt and no experience is earned **[bin]**. The engine
/// only plays the animations **[eng]**.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spar {
    pub opponent: usize,
    /// `0` PC strike, `1` PC duck, `2` trainer strike.
    pub phase: u8,
    /// Tick the current step ends.
    pub until: u64,
    /// Low strike of the PC's last turn.
    pub strike: u16,
}

#[derive(Default)]
pub struct EngineHost {
    pub world: World,
    pub camera: CameraState,
    /// Actors whose order a native cancelled since the last [`super::player::Player::tick`].
    pub stopped: Vec<usize>,
    /// Backdrop size in pixels.
    pub map_size: (f32, f32),
    /// Script globals (engine+0x4c5c).
    pub globals: Vec<i32>,
    pub campaign: HashMap<i32, i32>,
    pub objectives: Vec<Objective>,
    pub messages: VecDeque<Message>,
    /// Submitted by `EndSequence`, taken by the runtime each tick.
    pub new_sequences: Vec<Sequence>,
    pub ui_events: Vec<UiEvent>,
    /// Open popups `(serial, text)`; the first is shown.
    pub popups: VecDeque<(u64, i32)>,
    popup_serial: u64,
    pub mission_end_state: i32,
    /// #29: check victory on the next Hourglass second.
    pub end_check_requested: bool,
    /// `Victory` is the victory flag, followed by [`VictoryGate`]; `Defeat` ends the mission at once.
    pub outcome: Option<Outcome>,
    pub victory: VictoryGate,
    pub user_locked: bool,
    /// Ticks since a step that leads to the unlock ran (`Player::mind_lock`).
    pub lock_idle: u32,
    pub frozen: bool,
    pub debrief_requested: bool,
    pub ransom: i32,
    pub blazons: HashMap<usize, bool>,
    /// Entity the current handler is about (#74).
    pub context: Option<usize>,
    /// Entity of the class whose handler runs (#192).
    pub self_object: Option<usize>,
    pub current_handler: String,
    pub tick: u64,
    /// Number of the native being run.
    native: u16,
    /// Script mistakes; only the first 200 are kept.
    pub diagnostics: Vec<String>,
    pub diagnostic_count: usize,
    /// Typed handle arguments whose target has the wrong kind: (native, expected, got).
    pub kind_mismatches: Vec<(u16, ArgKind, String)>,
    pub world_ops: Vec<WorldOp>,
    pub sound_events: Vec<SoundEvent>,
    /// Money for the campaign purse (`FUN_00450b60(1, n)`).
    pub purse: i32,
    /// #229 delta not yet in `Scene::actions.purse`.
    pub(crate) confiscated_purse: i32,
    /// Set by the game shell: `campaign+0x17c` list head (#172), `campaign+0x1c0` (#261), game option
    /// `+0x57` (#173).
    pub campaign_current: i32,
    pub campaign_flag_1c0: bool,
    pub game_flag_57: bool,
    /// #139 `SetActorsFrozen` (`engine+0x4d84`): stops actor AI, sight and animation [bin]. Stored only:
    /// no shipped script holds it across ticks (S02 clears it in the same call, Str02 waits for
    /// messages 1001 / 1002 that nothing sends) [data].
    pub engine_flag_4d84: bool,
    /// Campaign / HQ state for the team natives, set by the game shell and read back at the mission's end.
    pub hq: crate::campaign::HqLink,
    /// #199/#200 (Sherwood): sector `0..13` → `(sector location, rate, spawn point locations)`
    /// (`FUN_00456a10`: `campaign+0x78 + i*0x34`).
    pub production: BTreeMap<i32, (u32, i32, Vec<u32>)>,
    /// #239: the production report dialog.
    pub production_report_requested: bool,
    /// #262: fade out and back in, `n` frames each (`FUN_0057bff0`): (start tick, n).
    pub screen_effect: Option<(u64, u32)>,
    /// #17 (`FUN_0052b070`): dialogs not shown yet.
    pub dialog_boxes: Vec<i32>,
    rng: u32,
    repulsors: usize,
    /// #218 (chief, man) and #219 (chief, `None`) calls of this tick, taken by `ai::patrol`.
    pub squad_changes: Vec<(usize, Option<usize>)>,
    /// #92 `SetPosture` calls of this tick (entity, posture), applied to the scene by the runtime sync.
    pub posture_changes: Vec<(usize, i32)>,
    /// Bit per PC slot.
    pub selected_mask: i32,
    beam_me: HashMap<i32, u32>,
    pub repulsive_points: BTreeMap<usize, RepulsivePoint>,
    pub picked_up_bonuses: BTreeSet<usize>,
    /// `slots` and `skills` of `profile.cpf` per PC entity.
    pub pc_tables: BTreeMap<usize, ([u32; 3], [u32; 4])>,
    /// #115 / #37 HUD slots (0..=5) switched off per PC. Game.exe only broadcasts HUD message 0x1c / 0x1d
    /// (`0x575760` → `0x546c3d`); no shipped script calls either native, so the engine just records them.
    disabled_actions: BTreeMap<usize, BTreeSet<i32>>,
    pub armed_mask: i32,
    pub current_actions: BTreeMap<usize, i32>,
    /// #117 writes of life (2) / concussion (3), drained every tick.
    pub vital_writes: Vec<(usize, i32, i32)>,
    /// #125 requests, applied after the handlers of the tick (`crate::ai::Ai::script_set_state`).
    pub ai_state_writes: Vec<(usize, i32)>,
    /// (entity, animation) → replacement.
    pub anim_replacements: BTreeMap<(usize, u16), u16>,
    /// Carrier → body.
    pub carried_corpses: BTreeMap<usize, usize>,
    /// Running bouts by PC entity **[eng]**.
    pub spars: BTreeMap<usize, Spar>,
    pub map_displayed: Option<i32>,
    /// Fallen merry men a reinforcement could still replace (`crate::reinforce`), for #253.
    pub replaceable: Vec<usize>,
    logged_record_actions: BTreeSet<i32>,
    /// #186..#189: (gate, flag, value).
    pub gate_flag_ops: Vec<(usize, usize, bool)>,
    /// #247: target slots.
    pub target_take_ops: Vec<usize>,
    /// #263 (`0x57c500`): target entity → linked anim/patch entities.
    pub linked_target_patches: BTreeMap<usize, Vec<usize>>,
    /// #25 (`0x578c70`): unnamed zone (location index) → its members when the tracker stopped updating them.
    pub frozen_zones: BTreeMap<usize, Vec<usize>>,
    /// Script class of each entity (copy of the runtime's), for #108.
    pub(crate) entity_class: Vec<Option<usize>>,
    /// (context, self object, handler) of the handlers that #108 interrupted.
    nested_saved: Vec<(Option<usize>, Option<usize>, String)>,
    /// "Display outlines" (options `+0x17`), set by the game shell for #106.
    pub outlines: bool,
    /// #107: the option changes (taken by the game shell).
    pub outlines_request: Option<bool>,
    /// Current profile's difficulty `0..=2` (#238), synced from the scene.
    pub difficulty: u8,
    /// Section-4 profile `+0x58` (0 man, 1 officer, ...) of each soldier entity (#141), synced from the scene.
    pub(crate) soldier_ranks: BTreeMap<usize, i32>,
    /// (NPC, human) entity pairs with a sight score above 0 (`FUN_00489680`) at the start of the tick, for #104;
    /// `None` unless the script calls #104 (`ScriptRuntime::sync_sight`).
    pub(crate) sight: Option<BTreeSet<(usize, usize)>>,
    /// #225: new sight range (level `+0x4cc0` and each NPC's `+0x6c0` / `+0x6c2`), applied after the handler.
    pub sight_range: Option<u16>,
    /// #153 (false) / #154 (true): (zone location, entity) whose ExitZone / EnterZone the runtime fires.
    pub(crate) zone_ops: Vec<(usize, usize, bool)>,
    /// Actors set down by #96 since the last zone pass (not saved).
    pub(crate) placed: Vec<usize>,
}

impl EngineHost {
    /// Unknown ids are ignored (0x5a2df0). H02 and Str01 repeat completion every second.
    pub(super) fn complete_objective(&mut self, text: i32) {
        let known = self.objectives.iter_mut().find(|o| o.text == text);
        if known.is_some_and(|o| !std::mem::replace(&mut o.done, true)) {
            self.ui_events.push(UiEvent::ObjectiveDone { text });
        }
    }

    pub fn new(world: World) -> EngineHost {
        EngineHost { world, rng: 0x1234_5678, selected_mask: 31, ..Default::default() }
    }

    pub fn diag(&mut self, msg: impl std::fmt::Display) {
        self.diagnostic_count += 1;
        if self.diagnostics.len() < 200 {
            self.diagnostics.push(format!("[{}] {msg}", self.current_handler));
        }
    }

    /// For known redundant calls of the game data: counted once.
    fn data_diag_once(&mut self, msg: &str) {
        let line = format!("[{}] {msg}", self.current_handler);
        if self.diagnostics.len() < 200 && !self.diagnostics.contains(&line) {
            self.diagnostics.push(line);
            self.diagnostic_count += 1;
        }
    }

    /// Diagnostic about an argument of the running native.
    fn bad_arg(&mut self, what: &str, h: u32) {
        let name = native_sig(self.native).map_or("?", |s| s.name);
        self.diag(format!("{name}: {what} {h:#x}"));
    }

    fn ent(&mut self, h: u32) -> Option<usize> {
        let e = unhandle(h, tag::ACTOR).filter(|&i| i < self.world.entities.len());
        if e.is_none() && h != 0 {
            self.bad_arg("bad actor handle", h);
        }
        e
    }

    /// Entity `h` if its kind passes `test`, else a diagnostic.
    fn ent_of_kind(&mut self, h: u32, test: fn(EntityKind) -> bool) -> Option<usize> {
        let e = self.ent(h)?;
        let ok = test(self.world.entities[e].kind);
        if !ok {
            self.bad_arg("wrong kind of actor", h);
        }
        ok.then_some(e)
    }

    fn npc(&mut self, h: u32) -> Option<usize> {
        self.ent_of_kind(h, EntityKind::is_npc)
    }

    fn edit(&mut self, h: u32, f: impl FnOnce(&mut Entity)) -> bool {
        self.ent(h).map(|i| f(&mut self.world.entities[i])).is_some()
    }

    /// Kind and `campaign::PC_PROFILES` index of PC `h`.
    fn pc_profile(&mut self, h: u32) -> Option<u32> {
        let e = self.ent(h)?;
        Some(&self.world.entities[e]).filter(|e| e.kind.is_pc())?.pc_index()
    }

    /// HQ SCOT heroes with their band members (`pc+0x5f8`), paired by start point, or in a save without them in
    /// band order as `Campaign::hq_member_for_hero` does [bin].
    fn band_pairs(&self) -> Vec<(usize, usize)> {
        if self.hq.band_spots.iter().any(Option::is_some) {
            let points = self.world.entities.iter().enumerate().filter(|(_, en)| en.kind == EntityKind::Hero).zip(0u16..);
            return points
                .filter(|((_, en), _)| en.sprite.is_some() && !en.removed)
                .filter_map(|((i, _), p)| Some((i, self.hq.band_spots.iter().position(|&s| s == Some(p))?)))
                .collect();
        }
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for (i, en) in self.world.entities.iter().enumerate() {
            if en.kind == EntityKind::Hero
                && en.sprite.is_some()
                && !en.removed
                && let Some(p) = en.pc_index()
                && let Some(b) = (0..self.hq.band_profiles.len())
                    .find(|b| pairs.iter().all(|(_, used)| used != b) && same_pc(self.hq.band_profiles[*b], p))
            {
                pairs.push((i, b));
            }
        }
        pairs
    }

    pub(crate) fn random(&mut self, n: i32) -> i32 {
        self.rng = self.rng.wrapping_mul(1_103_515_245).wrapping_add(12345);
        if n <= 0 { 0 } else { ((self.rng >> 16) % n as u32) as i32 }
    }

    /// Characters on the map inside sector `zone`; the members kept by #25 for a zone it froze.
    fn inside(&self, zone: u32) -> Vec<usize> {
        if let Some(members) = unhandle(zone, tag::LOCATION).and_then(|z| self.frozen_zones.get(&z)) {
            return members.clone();
        }
        let Some(loc) = self.world.sector(zone) else { return Vec::new() };
        let inside = |e: &Entity| e.kind.is_character() && e.present() && in_zone(e, loc);
        self.world.entities.iter().enumerate().filter(|(_, e)| inside(e)).map(|(i, _)| i).collect()
    }

    fn living_pcs(&self) -> impl Iterator<Item = usize> + '_ {
        self.world.pcs.iter().copied().filter(|&i| {
            let e = &self.world.entities[i];
            e.present() && !e.dead
        })
    }

    fn selected_pcs(&self) -> impl Iterator<Item = usize> + '_ {
        let pcs = self.world.pcs.iter().enumerate();
        pcs.filter(|&(k, &e)| self.selected_mask & slot_bit(k) != 0 && self.world.entities[e].present()).map(|(_, &e)| e)
    }

    fn pc_slot(&self, h: u32) -> Option<usize> {
        let e = unhandle(h, tag::ACTOR)?;
        self.world.pcs.iter().position(|&x| x == e)
    }

    fn patch(&self, h: u32) -> Option<usize> {
        unhandle(h, tag::PATCH).filter(|&p| p < self.world.patches.len())
    }

    fn gate(&self, h: u32) -> Option<usize> {
        unhandle(h, tag::GATE).filter(|&g| g < self.world.gates.len())
    }

    /// Entry of production sector `sector`, else a diagnostic.
    fn production_sector(&mut self, sector: i32) -> Option<&mut (u32, i32, Vec<u32>)> {
        if !(0..PRODUCTION_SECTOR_COUNT as i32).contains(&sector) {
            self.bad_arg("bad sector", sector as u32);
            return None;
        }
        Some(self.production.entry(sector).or_default())
    }

    /// Runs native `index` with integer arguments (handles as their raw value).
    #[cfg(test)]
    pub fn call_native_for_test(&mut self, index: u16, args: &[i32]) -> i32 {
        let a: Vec<NativeArg> = args.iter().map(|&v| NativeArg::Int(v)).collect();
        self.dispatch(index, &a).as_i32()
    }

    fn dispatch(&mut self, index: u16, args: &[NativeArg]) -> Value {
        self.native = index;
        let h = [0, 1, 2, 3].map(|n| args.get(n).map_or(0, |v: &NativeArg| v.raw_u32()));
        if native_sig(index).is_some_and(|s| s.returns.is_none()) {
            self.command(index, h);
            return Value::ZERO;
        }
        Value::from_i32(self.query(index, h))
    }

    /// The natives without a result; `h` = the raw arguments.
    fn command(&mut self, index: u16, h: [u32; 4]) {
        let i = h.map(|v| v as i32);
        match index {
            0 | 1 => {
                let Ok(id) = usize::try_from(i[0]) else { return };
                if id >= self.globals.len() {
                    if index == 1 {
                        self.diag(format!("SetScriptGlobal({id}) before InitScriptGlobal"));
                    }
                    self.globals.resize(id + 1, 0);
                }
                self.globals[id] = i[1];
            }
            17 => self.dialog_boxes.push(i[0]),
            24 => _ = self.edit(h[0], |e| e.minimap = i[1]),
            26 => {
                let (text, primary) = (i[0], i[1] != 0);
                if self.objectives.iter().all(|o| o.text != text) {
                    self.objectives.push(Objective { text, primary, done: false });
                    self.ui_events.push(UiEvent::ObjectiveAdded { text, primary });
                }
            }
            27 => self.complete_objective(i[0]),
            28 => self.mission_end_state = i[0],
            29 => self.end_check_requested = true,
            92 => {
                if let Some(e) = self.ent(h[0]) {
                    self.world.entities[e].posture = i[1];
                    self.posture_changes.push((e, i[1]));
                }
            }
            102 => {
                // InflictPain posts element 0x26 with HP damage and optionally 100 KO
                // (0x57757c..0x5775e3). The victim handles it like any other hit [bin].
                if let Some(entity) = self.ent(h[0]).filter(|&e| self.world.entities[e].kind.is_character()) {
                    let health = i[1].clamp(0, u16::MAX as i32) as u16;
                    let ko = if i[2] != 0 { 100 } else { 0 };
                    self.world_ops.push(WorldOp::Pain { entity, health, ko });
                }
            }
            109 | 110 => {
                let target = self.ent(h[0]);
                if target.is_some() || h[0] == 0 {
                    let (a1, a2) = if index == 110 { (i[2], i[3]) } else { (0, 0) };
                    self.messages.push_back(Message { target, msg: i[1], a1, a2 });
                }
            }
            // Humans only (`(type & 0xf) == 4`, `FUN_00575fc0` / `FUN_005760b0`). Both then call `0x486f50`, which is
            // `ret 8`: the stare does nothing in Game.exe [bin]. Only the argument checks are kept.
            130 | 131 => {
                let w = &self.world;
                let at = if index == 130 { w.entity(h[1]).map(|e| e.pos) } else { w.location_pos(h[1]) };
                if self.npc(h[0]).is_none() || at.is_none() {
                    self.bad_arg("bad npc or target", h[0]);
                }
            }
            132 => _ = self.edit(h[0], |e| e.path = unhandle(h[1], tag::PATH).map(|p| p as u16)),
            133 => {
                let post = self.world.location_pos(h[1]).map(|p| (p, (i[2] & 15) as u8));
                self.edit(h[0], |e| e.post = post);
            }
            // `0x418b80` also cancels his order, like #103 [bin].
            134 => {
                if self.edit(h[0], |e| {
                    (e.ai_locked, e.ai_lock_queues) = (true, i[1] != 0);
                    (e.moving, e.turn_to) = (None, None);
                }) {
                    self.stopped.extend(unhandle(h[0], tag::ACTOR));
                    self.world_ops.extend(unhandle(h[0], tag::ACTOR).map(|entity| WorldOp::AbortOrder { entity }));
                }
            }
            135 => {
                self.edit(h[0], |e| {
                    e.ai_locked = false;
                    e.release_to_ai();
                });
                let entity = unhandle(h[0], tag::ACTOR).filter(|&e| e < self.world.entities.len());
                self.world_ops.extend(entity.map(|entity| WorldOp::Unlocked { entity }));
            }
            137 => {
                // Noise type 0xb / 0xc (`FUN_00571160` → `FUN_0048ce80`); radius `FUN_0048cc20`.
                let at = self.world.location_pos_area_layer(h[0]);
                if !matches!(i[1], 0 | 1) {
                    self.diag(format!("Illegal noise ID {}", i[1]));
                }
                let radius = if i[1] == 1 { 500.0 } else { 400.0 };
                match at {
                    Some((pos, area, layer)) => self.world_ops.push(WorldOp::Noise { pos, area, layer, radius }),
                    None => self.diag("MakeNoise at NULL"),
                }
            }
            138 => _ = self.edit(h[0], |e| (e.ai_locked, e.ai_lock_queues) = (i[1] != 0, false)),
            139 => self.engine_flag_4d84 = i[0] != 0,
            140 => _ = self.edit(h[0], |e| e.walk_style = i[1]),
            // Coming out of the house makes him visible again (`0x57ece8`), so the engine keeps him active [bin].
            156 => {
                let building = unhandle(h[1], tag::BUILDING);
                if let (Some(entity), Some(building)) = (self.ent(h[0]), building) {
                    self.world_ops.push(WorldOp::House { entity, building });
                    let e = &mut self.world.entities[entity];
                    (e.active, e.building, e.area_building, e.moving) = (true, None, Some(building), None);
                }
            }
            162 => self.diag(format!("DebugPrint {}", i[0])),
            // HQ team (RHScript.cpp 0x579210..0x5795b0, `notes/campaign.md`).
            165 | 166 => {
                let Some(e) = self.ent(h[0]).filter(|&e| self.world.entities[e].kind.is_pc()) else {
                    return self.bad_arg("not a PC", h[0]);
                };
                if let Some((_, member)) = self.band_pairs().into_iter().find(|p| p.0 == e) {
                    if index == 166 {
                        self.hq.team.retain(|&x| x != member);
                    } else if !self.hq.team.contains(&member) {
                        self.hq.team.push(member);
                    }
                }
            }
            175 => _ = self.beam_me.insert(i[0], h[1]),
            177 => _ = self.edit(h[0], |e| e.attentive = i[1] != 0),
            178 | 179 => {
                if let Some(e) = self.ent(h[0]) {
                    self.blazons.insert(e, index == 178);
                }
            }
            180 => _ = self.edit(h[0], |e| e.invisible = i[1] != 0),
            186..=189 => {
                let Some(gate) = self.gate(h[0]) else { return self.bad_arg("bad gate", h[0]) };
                let (slot, value) = (GATE_FLAG_SLOTS[usize::from(index - 186)], i[1] != 0);
                self.world.gates[gate].flags[slot] = value;
                self.gate_flag_ops.push((gate, slot, value));
            }
            // (on, gate): door+0xac → +0x34 (`FUN_005787f0`).
            191 => match self.gate(h[1]) {
                Some(gate) => {
                    let open = i[0] != 0;
                    self.world.gates[gate].activation = open;
                    self.world_ops.push(WorldOp::Door { gate, open });
                }
                None => self.diag("Door for activation not found"),
            },
            194 => {
                if let Some(e) = self.ent_of_kind(h[0], |k| k == EntityKind::Scroll) {
                    let en = &mut self.world.entities[e];
                    en.scroll_status = i[1].clamp(0, 3);
                    self.world_ops.push(WorldOp::ScrollStatus { scroll: en.slot, status: en.scroll_status as u8 });
                }
            }
            196 => _ = self.campaign.insert(i[0], i[1]),
            198 => _ = self.edit(h[0], |e| _ = e.custom.insert(i[1], i[2])),
            // `0x5799d0` → `0x456a10` → `0x580330` [bin].
            199 => {
                if let Some(sector) = self.production_sector(i[0]) {
                    (sector.0, sector.1) = (h[1], i[2]);
                }
            }
            // `0x579a00` → `0x456a10` → `0x580220` [bin].
            200 => {
                if let Some(sector) = self.production_sector(i[0]) {
                    sector.2.push(h[1]);
                }
            }
            202 => _ = self.open_popup(UiEvent::Popup { text: i[0] }),
            214 => {
                if let Some(e) = self.ent_of_kind(h[0], |k| k == EntityKind::Soldier) {
                    self.world.entities[e].combat_trainer = true;
                }
            }
            // `FUN_0057aa70(chief, subordinate)`: the thunk (0x406e20) keeps the scripts' order.
            218 => {
                let (Some(c), Some(s)) = (self.npc(h[0]), self.npc(h[1])) else { return };
                let ents = &self.world.entities;
                let has_chief = |man| ents.iter().any(|e| e.subordinates.contains(&man));
                if c == s {
                    self.diag("AddAsSubordinate: a guard cannot be his own subordinate");
                } else if ents[c].subordinates.contains(&s) {
                    self.data_diag_once("AddAsSubordinate: ignored duplicate squad membership");
                } else if !ents[s].subordinates.is_empty() || has_chief(s) {
                    self.diag("AddAsSubordinate: the subordinate already is a chief or subordinate");
                } else if has_chief(c) {
                    self.diag("AddAsSubordinate: the chief is a subordinate");
                } else {
                    self.world.entities[c].subordinates.push(s);
                    self.squad_changes.push((c, Some(s)));
                }
            }
            219 => {
                if let Some(c) = self.npc(h[0]) {
                    self.world.entities[c].subordinates.clear();
                    self.squad_changes.push((c, None));
                }
            }
            220 => {
                if let Some(entity) = self.ent_of_kind(h[0], |k| k == EntityKind::Soldier) {
                    self.world_ops.push(WorldOp::AlertPath { entity });
                }
            }
            227 => {
                let removed = unhandle(h[0], tag::REPULSOR).and_then(|id| self.repulsive_points.remove(&id));
                if h[0] != 0 && removed.is_none() {
                    self.bad_arg("bad repulsor", h[0]);
                }
            }
            228 => _ = self.edit(h[0], |e| e.emoticon = Some((i[1], i[2]))),
            // `FUN_005729a0`: humans only ((type & 7) == 4); Tac03/Tac21 pass BOOM targets. PCs keep their
            // money; an NPC's (+0x4f0) goes to the purse.
            229 => match self.world.entity_mut(h[0]) {
                Some(e) if e.kind.is_pc() => {}
                Some(e) if e.kind.is_npc() => {
                    let taken = std::mem::take(&mut e.money);
                    self.purse += taken;
                    self.confiscated_purse += taken;
                }
                Some(e) if e.kind == EntityKind::Target => {
                    self.data_diag_once("ConfiscateMoney: ignored BOOM target");
                }
                _ => self.bad_arg("not a human", h[0]),
            },
            // The campaign band gains the member (`FUN_004522e0`).
            232 => {
                let Some(e) = self.ent(h[0]) else { return };
                if !self.world.pcs.contains(&e) {
                    self.world.pcs.push(e);
                }
                if let Some(p) = self.world.entities[e].pc_index()
                    && !self.hq.gang_added.contains(&p)
                {
                    self.hq.gang_added.push(p);
                }
            }
            // `FUN_005785f0` → `FUN_0048ec00` (npc, scroll or NULL): dropped where the NPC goes down **[eng: the drop]**.
            233 => {
                let scroll = unhandle(h[1], tag::ACTOR);
                if scroll.is_some_and(|s| self.world.entities.get(s).is_none_or(|e| e.kind != EntityKind::Scroll)) {
                    return self.bad_arg("not a scroll", h[1]);
                }
                if let Some(e) = self.npc(h[0]) {
                    for en in &mut self.world.entities {
                        if scroll.is_some() && en.carried_scroll == scroll {
                            en.carried_scroll = None;
                        }
                    }
                    self.world.entities[e].carried_scroll = scroll;
                }
            }
            237 => self.ransom = i[0],
            // `0x57b160` → `0x5a1c30` → `0x53a000`: Sherwood's production report dialog **[bin]**.
            239 => (self.debrief_requested, self.production_report_requested) = (true, true),
            241 => self.hq.recruits.push((i[0], i[1], i[2])),
            242 => match self.pc_profile(h[0]) {
                Some(p) => self.hq.experiences.push((p, i[1], i[2])),
                None => self.bad_arg("not a PC", h[0]),
            },
            244 | 254 => {
                let Some(patch) = self.patch(h[0]) else { return };
                let (state, on) = (&mut self.world.patches[patch], i[1] != 0);
                if index == 244 {
                    state.anim_active = on;
                    self.world_ops.push(WorldOp::PatchAnim { patch, active: on });
                } else {
                    state.flag_c = on;
                    self.world_ops.push(WorldOp::PatchFlagC { patch, value: on });
                }
            }
            // Target type 9 only (`FUN_0057b450`): toggles target+0x168 bits 0x404.
            247 => match self.world.entity_mut(h[0]).filter(|e| e.kind == EntityKind::Target) {
                Some(e) => {
                    e.take_target = !e.take_target;
                    self.target_take_ops.push(e.slot);
                }
                None => self.bad_arg("not a target", h[0]),
            },
            251 => self.sound_events.push(SoundEvent::Jingle(6)),
            252 => _ = self.edit(h[0], |e| e.posture = 2),
            // (pc or NULL, add) (`FUN_0057bdb0`): UI command 0x12 (select) or 0xd (add); NULL = deselect all.
            257 => {
                if h[0] == 0 {
                    self.selected_mask = 0;
                } else if self.ent(h[0]).is_some()
                    && let Some(k) = self.pc_slot(h[0])
                {
                    self.selected_mask = slot_bit(k) | if i[1] != 0 { self.selected_mask } else { 0 };
                }
            }
            260 => _ = self.edit(h[0], |e| e.action_state = i[1]),
            262 => self.screen_effect = Some((self.tick, i[0].max(0) as u32)),
            // (target, anim) (`FUN_0057c500`): `[target+0x16c]` gains an actor with `type & 3 == 1`.
            263 => {
                let entity = |h: u32, test: fn(EntityKind) -> bool| {
                    unhandle(h, tag::ACTOR).filter(|&e| self.world.entities.get(e).is_some_and(|e| test(e.kind)))
                };
                match (entity(h[0], |k| k == EntityKind::Target), entity(h[1], EntityKind::is_anim)) {
                    (Some(target), Some(anim)) => {
                        let list = self.linked_target_patches.entry(target).or_default();
                        if !list.contains(&anim) {
                            list.push(anim);
                        }
                    }
                    _ => self.bad_arg("bad target or anim", h[0]),
                }
            }
            // (npc, id < 120, forbid) (`FUN_00573010` → `FUN_00419a40`).
            264 => {
                if !(0..120).contains(&i[1]) {
                    self.diag(format!("ForbidNPCRemark id {} >= 120", i[1]));
                } else if let Some(e) = self.npc(h[0]) {
                    let remarks = &mut self.world.entities[e].forbidden_remarks;
                    remarks.retain(|&x| x != i[1]);
                    if i[2] != 0 {
                        remarks.push(i[1]);
                    }
                }
            }
            // `0x576170`: game `+0xdc` → `+0x113 = 1`, `FUN_005e5260`, then HUD message 0x24, which opens the
            // F11 cheat console (`FUN_005138b0`, `0x512879`). The engine has no console (Options → Cheats) [eng].
            23 => self.data_diag_once("OpenCheatConsole: no console in the engine (Options → Cheats)"),
            25 => self.freeze_zone(h[0]),
            // `0x5786b0` → `FUN_004d9330(npc, 0)`: game `+0xd4` = the NPC whose view cone is drawn (the cursor picks
            // it in field-of-vision mode, `0x4dd499`); the engine draws every cone in that mode [eng]. With the
            // developer flag `DAT_006c068d` ("Dies irae", `0x4db7a0`) the NPC is killed instead (element 0x26,
            // 10000 damage); retail scripts cannot set it.
            105 => _ = self.npc(h[0]),
            107 => {
                let on = i[0] & 0xff != 0;
                if on != self.outlines {
                    self.outlines = on;
                    self.outlines_request = Some(on);
                }
            }
            // `0x576eb0`: soldier `+0xa14` = decision (n + 3 for n in 0..=16, 0 for 99; n + 100: same, `+0xa18`
            // clear), error otherwise. Nothing in Game.exe reads `+0xa14` / `+0xa18` [bin: scan of `.text`].
            136 => {
                let n = if i[1] >= 100 { i[1] - 100 } else { i[1] };
                if self.ent_of_kind(h[0], |k| k == EntityKind::Soldier).is_some() && !(0..=16).contains(&n) && n != 99 {
                    self.diag(format!("ForceBattleDecision: illegal decision {}", i[1]));
                }
            }
            // `0x5782a0`: sector `+0x34` (active, which only the grid queries `FUN_004e89d0` / `FUN_004e8fc0` read) and
            // the copy in each of its grid entries. The zone tracker (`0x46ea20`), #97 (`0x57ff00`) and #158 / #204
            // / #205 (list `+0xcc`) do not look at it [bin], so nothing a script sees changes.
            157 => {
                if self.world.sector(h[0]).is_none() {
                    self.bad_arg("bad zone", h[0]);
                }
            }
            // `0x5790b0`: soldier `+0xa20` (company, from BORG `0x4a1f99`). Its only reader `0x430737` compares it
            // with AI `+0x338`, which only the constructors set (0), so it never counts [bin].
            176 => _ = self.ent_of_kind(h[0], |k| k == EntityKind::Soldier),
            // `0x5786f0` → `0x57dea0`: `obj+0xb4 = 1`, the other arguments unused. On a walk area that is the
            // valid flag of a list iterator cache (ctor `0x57d52d`); nothing to model.
            190 => {}
            225 => self.sight_range = Some(i[0] as u16),
            // Record*; #155 (`0x578c50`) is a no-op in Game.exe.
            _ => {}
        }
    }

    /// #25 `ForceEmergencyBox(zone, n)` (`0x578c70` → `0x57ff70`) [bin]: refused on a named zone (`+0xb8`, "not a
    /// motion area": the check and the message fit a walk area, which a script cannot name). Otherwise the
    /// sector's flags become `0x20000` and `+0xf0 = (float)n` (no reader found in `RHsector.cpp`). Without flag 8
    /// the zone tracker `0x46ea20` skips the zone, so its member list (#158 / #204 / #205) stays as it is.
    fn freeze_zone(&mut self, h: u32) {
        let zone = unhandle(h, tag::LOCATION).filter(|_| self.world.sector(h).is_some());
        let named = self.world.sector(h).is_some_and(|l| matches!(&l.kind, LocationKind::Sector { name: Some(_), .. }));
        match zone {
            Some(z) if !named => {
                if !self.frozen_zones.contains_key(&z) {
                    let members = self.inside(h);
                    self.frozen_zones.insert(z, members);
                }
            }
            _ => self.bad_arg("ForceEmergencyBox on a sector that is not a motion area", h),
        }
    }

    /// #153 / #154 (`0x577220` / `0x577390`) [bin]: the zone must be a sector and the actor a character inside it
    /// (both natives look the actor up in the zone's member list `+0xcc` and refuse him when he is not there).
    /// #153 then takes him off the list and runs ExitZone (`0x57fdb0`); the tracker puts him back next tick and
    /// runs EnterZone if he is still inside. #154 finds him already listed: `0x57fcc0` warns "entering a script
    /// sector twice" and runs EnterZone again.
    fn zone_member(&mut self, h: [u32; 4], enter: bool) -> i32 {
        let Some(zone) = unhandle(h[1], tag::LOCATION).filter(|_| self.world.sector(h[1]).is_some()) else {
            self.bad_arg("illegal script zone", h[1]);
            return 0;
        };
        let Some(e) = self.ent_of_kind(h[0], EntityKind::is_character) else { return 0 };
        if !self.inside(h[1]).contains(&e) {
            self.bad_arg("actor not inside the script zone", h[0]);
            return 0;
        }
        if !enter && let Some(members) = self.frozen_zones.get_mut(&zone) {
            members.retain(|&m| m != e);
        }
        self.zone_ops.push((zone, e, enter));
        1
    }

    /// The natives with a result; `h` = the raw arguments.
    fn query(&mut self, index: u16, h: [u32; 4]) -> i32 {
        let i = h.map(|v| v as i32);
        let w = &self.world;
        let entity = w.entity(h[0]);
        let is = |test: fn(&Entity) -> bool| i32::from(entity.is_some_and(test));
        let get = |value: fn(&Entity) -> i32| entity.map_or(0, value);
        let nth = |list: &[usize], k: i32| actor(usize::try_from(k).ok().and_then(|k| list.get(k).copied()));
        match index {
            2 => usize::try_from(i[0]).ok().and_then(|id| self.globals.get(id)).copied().unwrap_or(0),

            3..=9 => {
                let (tag, len) = [
                    (tag::ACTOR, w.entities.len()),
                    (tag::GATE, w.gates.len()),
                    (tag::PATCH, w.patches.len()),
                    (tag::LOCATION, w.locations.len()),
                    (tag::SOUND, usize::MAX),
                    (tag::BUILDING, w.building_count.max(1) + 64),
                    (tag::PATH, w.path_count),
                ][usize::from(index - 3)];
                let found = usize::try_from(i[0]).ok().filter(|&k| k < len);
                if found.is_none() && i[0] != -1 {
                    self.bad_arg("index out of range", h[0]);
                }
                found.map_or(0, |k| handle(tag, k) as i32)
            }
            10..=16 => {
                let tag = [tag::ACTOR, tag::GATE, tag::PATCH, tag::LOCATION, tag::SOUND, tag::BUILDING, tag::PATH];
                unhandle(h[0], tag[usize::from(index - 10)]).map_or(-1, |i| i as i32)
            }

            18..=20 => {
                let Some(p) = w.location_pos(h[0]) else {
                    self.diag("Trying to move the camera to NULL");
                    return 0;
                };
                match index {
                    18 => self.scroll_camera(p, SCROLL_SPEED),
                    19 => self.scroll_camera(p, f32::from_bits(h[1]).max(1.0)),
                    _ => self.camera_to(p, None),
                }
                1
            }
            21 => {
                self.set_zoom(f32::from_bits(h[0]));
                1
            }
            // Sequences: the VM builds them.
            30..=57 | 59..=66 | 69..=71 | 212 | 243 => 1,
            // `0x575ee0`. #58 (`0x6390a0`) and #129 (`0x575f70`) are no-ops in Game.exe.
            127 => {
                self.diag("SetAIAttitude is obsolete");
                0
            }

            74 => actor(self.context),
            75 => w.entities.len() as i32,
            76 => is(|e| e.kind.is_anim()),
            77 => is(|e| matches!(e.kind, EntityKind::Bonus | EntityKind::Scroll | EntityKind::Target)),
            78 => is(|e| e.kind.is_character()),
            79 => is(|e| e.kind.is_pc()),
            80 => is(|e| e.kind.is_npc()),
            81 => is(|e| e.kind == EntityKind::Soldier),
            82 => is(|e| e.kind == EntityKind::Civilian),
            84 => is(|e| e.kind == EntityKind::Cart),
            85 => i32::from(h[0] == 0),
            86 => i32::from(h[0] == h[1]),
            87 => is(|e| e.dead),
            88 => is(|e| e.ko),
            89 => is(|e| e.tied),
            90 => is(Entity::hs),
            91 => get(|e| e.posture),
            93 => get(|e| e.dir.into()),
            94 => i32::from(self.edit(h[0], |e| {
                if i[1] >= 0 {
                    e.dir = (i[1] & 15) as u8;
                    e.scripted = true;
                }
            })),
            95 => match entity.map(|e| (e.pos, e.layer)) {
                Some((pos, layer)) => self.world.temp_location(pos, layer) as i32,
                None => {
                    self.bad_arg("bad actor", h[0]);
                    0
                }
            },
            96 => {
                let target = w.location_pos_area_layer(h[1]);
                if h[1] != 0 && target.is_none() {
                    self.bad_arg("bad location", h[1]);
                    return 0;
                }
                // `0x5718d0`, `loc == NULL`: `+0x12 = 0`, `+0x88 = 1`, and on an NPC (`type & 0xf == 4`) whose AI is not
                // locked (`AI+0x1c4`, `+0x660` from the element) `LockAI(actor, false)` (`0x418b80`, as #134 does at
                // `0x576dcf`), which aborts his current order (`0x46bcb0(8)`, unless order `0x7f`). A locked NPC or a
                // PC (`0x4e3660(0)` only) keeps walking unseen: the mover only skips the anticollision while `+0x12`
                // is clear (`0x5b8af3..0x5b8b03`); so does `Deactivate` (#113, `+0x12 = 0` alone) [bin].
                // A point only sets the position (`0x464530` on `[actor+0x50]+4`), the layer (`+0xde` = loc `+0x20`) and
                // walk area (`+0xe0` = loc `+0x24`) and seats the actor on its ground (`0x57d800` → `0x55fa20`,
                // `0x55f290`, `0x5bd560`); the order and its path stay (`0x5719cd..0x571a2d`), so a walk, the player's or
                // a sequence's, goes on to its goal from the new spot: `WorldOp::Place` [bin].
                let abort = target.is_none() && entity.is_some_and(|e| e.kind.is_npc() && !e.ai_locked);
                if let Some(entity) = unhandle(h[0], tag::ACTOR).filter(|&e| e < w.entities.len()) {
                    self.placed.push(entity);
                    match target {
                        None if abort => {
                            self.world_ops.push(WorldOp::AbortOrder { entity });
                            self.stopped.push(entity);
                        }
                        None => {}
                        Some((pos, area, layer)) => self.world_ops.push(WorldOp::Place { entity, pos, area, layer }),
                    }
                }
                i32::from(self.edit(h[0], |e| {
                    match target {
                        None if abort => {
                            (e.active, e.removed) = (false, true);
                            (e.ai_locked, e.ai_lock_queues, e.moving, e.anim) = (true, false, None, None);
                            e.turn_to = None;
                        }
                        None => (e.active, e.removed) = (false, true),
                        Some((p, _, layer)) => {
                            e.active |= e.removed;
                            (e.removed, e.pos, e.layer) = (false, p, layer);
                        }
                    }
                    e.scripted = true;
                }))
            }
            97 => {
                let zone = w.sector(h[1]);
                i32::from(entity.is_some_and(|e| e.present() && zone.is_some_and(|z| in_zone(e, z))))
            }
            // `0x577cf0`: building 0 = any building (area bit 13) **[bin]**.
            98 => {
                let building = entity.and_then(|e| e.building.or(e.area_building));
                let want = unhandle(h[1], tag::BUILDING);
                i32::from(building.is_some() && (want.is_none() || building == want))
            }
            99 => {
                let was = is(|e| e.blipped);
                self.edit(h[0], |e| e.blipped = false);
                was
            }
            100 => is(|e| matches!(e.action_state, 3 | 9) || e.moving.is_some_and(|m| m.speed > WALK_SPEED)),
            101 => unhandle(h[0], tag::ACTOR).map_or(0, |e| self.current_action(e)),
            // Cancels his order (`0x571b30` → `FUN_0046bcb0`).
            103 => {
                let known = self.edit(h[0], |e| (e.moving, e.turn_to) = (None, None));
                if let Some(entity) = unhandle(h[0], tag::ACTOR).filter(|_| known) {
                    self.stopped.push(entity);
                    self.world_ops.push(WorldOp::AbortOrder { entity });
                }
                i32::from(known)
            }
            112 => {
                self.selected_mask = i[0];
                1
            }

            113 | 114 => i32::from(self.edit(h[0], |e| {
                e.active = index == 114;
                e.removed &= !e.active;
            })),
            // `0x575760`: a PC and a HUD slot 0..=5, else a script error [bin].
            115 => match self.ent_of_kind(h[0], EntityKind::is_pc) {
                Some(e) if (0..=5).contains(&i[1]) => {
                    self.set_action_available(e, i[1], i[2] != 0);
                    1
                }
                Some(_) => {
                    self.diag(format!("SetActionAvailable: no action {}", i[1]));
                    0
                }
                None => 0,
            },
            116 => i32::from(self.edit(h[0], |e| e.character_available = i[1] != 0)),
            // Property 1 = the NPC's money (+0x4f0, `FUN_00571fb0`).
            117 if i[1] == 1 => i32::from(self.edit(h[0], |e| e.money = i[2])),
            118 if i[1] == 1 => entity.map_or(-1, |e| e.money),
            117 => {
                let set = self.edit(h[0], |e| _ = e.properties.insert(i[1], i[2]));
                // 2 = life (vfunc `+0xd4`), 3 = concussion (`+0xdc`), `FUN_00572300` [bin].
                if let Some(e) = unhandle(h[0], tag::ACTOR).filter(|_| set && matches!(i[1], 2 | 3)) {
                    self.vital_writes.push((e, i[1], i[2]));
                }
                i32::from(set)
            }
            118 => entity.and_then(|e| e.properties.get(&i[1]).copied()).unwrap_or(0),
            119 | 120 => {
                let kind = if index == 119 { EntityKind::Civilian } else { EntityKind::Soldier };
                i32::from(w.entities.iter().any(|e| e.kind == kind && e.dead))
            }
            121 | 122 => {
                let kind = if index == 121 { EntityKind::Soldier } else { EntityKind::Civilian };
                w.entities.iter().filter(|e| e.kind == kind && e.present()).map(|e| e.alert).max().unwrap_or(0)
            }
            123 => i32::from(self.edit(h[0], |e| e.alert = i[1])),
            124 => get(|e| e.alert),
            125 => i32::from(self.set_ai_state(h[0], i[1])),
            126 => get(|e| e.ai_state),
            // `FUN_00575f00`: the side (vfunc +0x130), 1 for enemy soldiers and the sheriff's civilians [bin].
            128 => is(|e| e.sheriff_civilian || e.kind == EntityKind::Soldier && !e.ally),
            142 => is(|e| e.active),
            143 => i32::from(self.edit(h[0], |e| e.active = i[1] != 0)),
            144 => i32::from(self.patch(h[0]).is_some_and(|p| w.patches[p].active)),
            145 | 146 => self.set_patch(h[0], index == 145),
            147..=151 => {
                let event = match (index, unhandle(h[0], tag::SOUND)) {
                    (147, _) => SoundEvent::StopAll,
                    (148, _) => SoundEvent::RestartAmbient,
                    (149, Some(source)) => SoundEvent::Play(source),
                    (150, Some(source)) => SoundEvent::Stop(source),
                    (_, Some(source)) => SoundEvent::Destroy(source),
                    _ => return 1,
                };
                self.sound_events.push(event);
                1
            }
            // Visible again and off the building's list, but he stays in its area (`0x57ec80`) [bin].
            152 => {
                let inside = entity.is_some_and(|e| e.building.or(e.area_building).is_some());
                if inside {
                    self.edit(h[0], |e| (e.active, e.building) = (true, None));
                }
                i32::from(inside)
            }
            158 => nth(&self.inside(h[0]), 0),
            160 => match (w.location_pos(h[0]), w.location_pos(h[1])) {
                (Some(p), Some(q)) => (p.0 - q.0).hypot(p.1 - q.1) as i32,
                _ => 0,
            },
            161 => self.random(i[0]),
            // In the HQ the "gang" is the next mission team (`campaign+0x1b4`, 0x5791d0 / 0x5791f0 → `0x4e3020`).
            163 if self.hq.in_hq => self.hq.team.len() as i32,
            164 if self.hq.in_hq => {
                let member = usize::try_from(i[0]).ok().and_then(|k| self.hq.team.get(k));
                actor(self.band_pairs().iter().find(|(_, b)| Some(b) == member).map(|p| p.0))
            }
            163 | 216 => w.pcs.len() as i32,
            164 | 217 => nth(&w.pcs, i[0]),
            167 => self.hq.required.len() as i32,
            168 => {
                let Some(&want) = usize::try_from(i[0]).ok().and_then(|k| self.hq.required.get(k)) else {
                    self.bad_arg("index out of range", h[0]);
                    return 0;
                };
                // `FUN_004e3090`.
                let wanted = |q: u32| q == want || (q <= 1 && want <= 1);
                actor(w.pcs.iter().copied().find(|&e| w.entities.get(e).and_then(Entity::pc_index).is_some_and(wanted)))
            }
            169 => i32::from(self.pc_profile(h[0]).is_some_and(|p| self.hq.required.contains(&p))),
            170 => i32::from(self.hq.team_valid()),
            171 => self.hq.previous,
            172 => self.campaign_current,
            173 => i32::from(self.game_flag_57),
            174 if self.hq.in_hq => self.hq.hq_method,
            // Standalone Sherwood has no chosen mission: the limit of `Campaign::hq_link`.
            174 if w.is_hq => crate::campaign::MAX_TEAM as i32,
            174 => {
                self.diag("HQMissionMethod outside the HQ mission");
                0
            }
            181 => is(|e| e.invisible),
            182..=185 => match self.gate(h[0]) {
                Some(g) => i32::from(w.gates[g].flags[GATE_FLAG_SLOTS[usize::from(index - 182)]]),
                None => {
                    self.bad_arg("bad gate", h[0]);
                    0
                }
            },
            192 => actor(self.self_object),
            193 => get(|e| e.scroll_status),
            195 => self.campaign.get(&i[0]).copied().unwrap_or(0),
            197 => entity.and_then(|e| e.custom.get(&i[1]).copied()).unwrap_or(0),
            201 => self.beam_me.get(&i[0]).map_or(0, |&l| l as i32),
            204 => self.inside(h[0]).len() as i32,
            205 => nth(&self.inside(h[0]), i[1]),
            206 => i[0] & i[1],
            207 => i[0] | i[1],
            208 => i[0] ^ i[1],
            // `0x57a2b0`: any valid PC element, in any state [bin].
            209 => {
                let pc = unhandle(h[0], tag::ACTOR).filter(|&e| w.entities[e].kind.is_pc());
                i32::from(pc.is_some_and(|e| self.pc_has_action(e, i[1])))
            }
            // Some PC (`game +0x493c`) with the action's skill/item (`FUN_0049d4f0` / `FUN_0049d560`) [bin]:
            // #210 (`0x57a4c0`) in any state; #253 (`0x57b800`) not dead, or dead but replaceable by a
            // reinforcement (`FUN_004e2390`); #255 (`0x57a6d0`) alive (`+0x4e8`).
            // None looks at `CharacterAvailable` (#38): H10 relies on it.
            210 | 253 | 255 => i32::from(w.pcs.iter().any(|&e| {
                let en = &w.entities[e];
                let there = en.active && !en.removed && !en.dead;
                let there = there || index == 210 || index == 253 && self.replaceable.contains(&e);
                there && self.pc_has_action(e, i[0])
            })),
            // `0x57a8e0`: the first PC who is Robin (`+0x5f5`, set for these two profiles at `0x48f3a6`, `0x48f4c0`),
            // in any state; null without him [bin].
            211 => actor(w.pcs.iter().copied().find(|&e| {
                let profile = w.entities[e].profile.as_deref().unwrap_or_default();
                matches!(profile.split(" (").next(), Some("RobinHood" | "RobinTown"))
            })),
            213 => match (w.location_pos_area_layer(h[0]), w.location_pos(h[1])) {
                (Some((p, _, layer)), Some(q)) => {
                    let t = f32::from_bits(h[2]);
                    self.world.temp_location((p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t), layer) as i32
                }
                _ => 0,
            },
            // Active object with subtype 0x1a + i (i = 0..6) (`FUN_0057a950`).
            215 => {
                let Some(subtype) = (0..=6).contains(&i[0]).then(|| 0x1a + i[0] as u16) else { return 0 };
                let wanted = |e: &Entity| e.kind == EntityKind::Bonus && e.present() && e.subtype == subtype;
                actor(w.entities.iter().position(wanted))
            }
            // Rider (vfunc +0xf4 = `0x4a5680`, profile `+0x5c` bit 1, `FUN_0057ad90`): set on exactly the `SDRD`
            // records [bin + data].
            221 => is(|e| e.kind == EntityKind::Soldier && e.class_code.as_deref() == Some("SDRD")),
            222 => is(|e| !e.blipped),
            223 => i32::from(unhandle(h[0], tag::ACTOR).is_some_and(|e| self.blazons.get(&e) == Some(&true))),
            224 => {
                let Some(pos) = w.location_pos(h[0]) else {
                    self.bad_arg("bad location", h[0]);
                    return 0;
                };
                self.repulsors += 1;
                let (radius, strength) = (f32::from_bits(h[1]), f32::from_bits(h[2]));
                self.repulsive_points.insert(self.repulsors, RepulsivePoint { pos, radius, strength, kind: i[3] });
                handle(tag::REPULSOR, self.repulsors) as i32
            }
            230 | 246 => {
                i32::from(w.sector(h[0]).is_some_and(|z| self.living_pcs().all(|p| in_zone(&w.entities[p], z))))
            }
            231 => i32::from(w.sector(h[0]).is_some_and(|z| {
                let there = |e: &&Entity| e.kind == EntityKind::Soldier && e.present() && in_zone(e, z);
                w.entities.iter().filter(there).all(Entity::hs)
            })),
            234 => i32::from(!self.blazons.is_empty() && self.blazons.values().all(|&v| v)),
            235 => {
                let bonus = self.ent_of_kind(h[0], |k| k == EntityKind::Bonus);
                i32::from(bonus.is_some_and(|e| self.picked_up_bonuses.contains(&e)))
            }
            236 => self.ransom,
            240 => is(|e| e.active && !e.removed),
            245 => self.living_pcs().count() as i32,
            248 => i32::from(self.selected_pcs().any(|e| handle(tag::ACTOR, e) == h[0])),
            249 => self.selected_pcs().count() as i32,
            250 => nth(&self.selected_pcs().collect::<Vec<_>>(), i[0]),
            256 => match entity.filter(|e| e.kind.is_pc()) {
                Some(e) => pc_type(e.profile.as_deref().unwrap_or("")),
                None => {
                    self.bad_arg("not a PC", h[0]);
                    -1
                }
            },
            // The PC's HUD action slot +0xa2 (`FUN_0057bed0`).
            258 => i32::from(self.pc_slot(h[0]).is_some_and(|k| self.armed_mask & slot_bit(k) != 0)),
            259 => get(|e| e.action_state),
            261 => i32::from(self.campaign_flag_1c0),
            // `0x5714b0`: `FUN_0054b150(show, 0)` opens / closes the minimap (animated), like `RecordDisplayMap`.
            22 => {
                self.map_displayed = Some(i[0] & 0xff);
                1
            }
            // `0x578160`: an NPC and a human (else script errors), then `FUN_00489e80`: sight score
            // `FUN_00489680` > 0.
            104 => match (self.npc(h[0]), self.ent_of_kind(h[1], EntityKind::is_character)) {
                (Some(npc), Some(human)) => {
                    i32::from(self.sight.as_ref().is_some_and(|s| s.contains(&(npc, human))))
                }
                _ => 0,
            },
            // `0x578820`: options singleton `FUN_00546050()+0x17`.
            106 => i32::from(self.outlines),
            // Only reached when the actor has no script class (#108 runs through `nested_call`).
            108 => 0,
            // `0x579a30`: section-4 profile `+0x58` via `+0xa1c`.
            141 => match self.ent_of_kind(h[0], |k| k == EntityKind::Soldier) {
                Some(e) => self.soldier_ranks.get(&e).copied().unwrap_or(0),
                None => 0,
            },
            153 => self.zone_member(h, false),
            154 => self.zone_member(h, true),
            // `0x57b150`: current profile (`0x6c0e48` → `+0x28`) `+0x1c`, as the Hard punch test `0x477bab`.
            238 => i32::from(self.difficulty),
            // #58, #129: no-ops in Game.exe.
            _ => 0,
        }
    }

    /// #145 (`0x570e30` → `0x550150`) toggles an active repeatable patch off and ignores other active ones;
    /// #146 (`0x570e50` → `0x550220`) always switches off. `IsPatchActive` (`patch+0`) of an `a1` patch only
    /// changes once its group 149 has played (`FUN_004aa2f0` → `FUN_00550070`): the mirror is re-synced from
    /// the scene every tick.
    fn set_patch(&mut self, h: u32, on: bool) -> i32 {
        let Some(patch) = self.patch(h) else {
            self.bad_arg("bad patch", h);
            return 0;
        };
        let flag = |list: &[bool]| list.get(patch).copied().unwrap_or(false);
        let (repeatable, animates) = (flag(&self.world.patch_repeatable), flag(&self.world.patch_animates));
        let state = &mut self.world.patches[patch].active;
        if !on {
            *state = false;
        } else if !animates {
            *state = crate::world::patches::activate_result(*state, repeatable);
        }
        self.world_ops.push(WorldOp::Patch { patch, active: on });
        1
    }

    /// Records a typed handle argument that does not name an object of that kind.
    fn check_kind(&mut self, index: u16, a: NativeArg) {
        let NativeArg::Handle(k, h) = a else { return };
        let w = &self.world;
        let entity = w.entity(h);
        let is = |test: fn(EntityKind) -> bool| entity.is_some_and(|e| test(e.kind));
        let ok = match k {
            _ if h == 0 => true,
            ArgKind::Pc => is(EntityKind::is_pc),
            ArgKind::Npc => is(EntityKind::is_npc),
            ArgKind::Soldier => is(|k| k == EntityKind::Soldier),
            ArgKind::Human => is(EntityKind::is_character),
            ArgKind::Scroll => is(|k| k == EntityKind::Scroll),
            ArgKind::Target => is(|k| k == EntityKind::Target),
            ArgKind::Anim => is(EntityKind::is_anim),
            ArgKind::Actor | ArgKind::Object => entity.is_some(),
            ArgKind::Zone => w.sector(h).is_some(),
            ArgKind::Location => w.location_pos(h).is_some(),
            ArgKind::Gate => unhandle(h, tag::GATE).is_some(),
            ArgKind::Patch => unhandle(h, tag::PATCH).is_some(),
            ArgKind::Path => unhandle(h, tag::PATH).is_some(),
            _ => true,
        };
        if !ok && self.kind_mismatches.len() < 1000 {
            let got = entity.map_or_else(|| format!("{h:#x}"), |e| format!("{:?}", e.kind));
            self.kind_mismatches.push((index, k, got));
        }
    }

    /// Shows a popup / dialog until [`super::ScriptRuntime::close_popup`]; returns its serial.
    pub fn open_popup(&mut self, ev: UiEvent) -> u64 {
        let text = match ev {
            UiEvent::Popup { text } | UiEvent::Dialog { text } => text,
            _ => -1,
        };
        self.popup_serial += 1;
        self.popups.push_back((self.popup_serial, text));
        self.ui_events.push(ev);
        self.popup_serial
    }

    /// Start a camera move (px/tick) or jump (`None`).
    pub fn camera_to(&mut self, p: (f32, f32), speed: Option<f32>) {
        match speed.filter(|_| self.camera.pos.is_some()) {
            Some(s) => self.camera.moving = Some((p, s)),
            None => {
                (self.camera.pos, self.camera.moving) = (Some(p), None);
                self.camera.jumps += 1;
            }
        }
        self.camera.lock = None;
        self.camera.ramp = None;
        self.camera.serial += 1;
    }

    /// Zooms to 0.5, 1 or 2 (`0x4ce79e..0x4ce8bf`, table `+0x489c`), one level after the other, 8 ticks each
    /// (`0x4c9119`); any other value is dropped. Returns the ticks it takes [bin].
    pub fn set_zoom(&mut self, zoom: f32) -> u64 {
        let level = |z: f32| [0.5, 1.0, 2.0].iter().position(|&l| l == z);
        let Some(to) = level(zoom) else { return 0 };
        let from = self.camera.zoom.and_then(level).unwrap_or(1);
        self.camera.zoom = Some(zoom);
        8 * from.abs_diff(to) as u64
    }

    /// Start a scroll at `speed` that then follows [`scroll_ramp`].
    pub fn scroll_camera(&mut self, p: (f32, f32), speed: f32) {
        self.camera_to(p, Some(speed));
        self.camera.ramp = Some(0);
    }

    /// PC entity `entity` has the item of script action `action` in its profile slots (`FUN_0049d4f0`: profile
    /// `+0x5fc`, three dwords at `+0x48`) or skills (`FUN_0049d560`: four at `+0x5c`) [bin]. The four functions share
    /// the jump table (`0x57a448`, ..): 0..=21 is item 1..=22, 22 an error, 23..=29 the item itself. Neither looks at the HUD
    /// availability of #115 (`0x57a2b0`, `0x57a4c0`, `0x57b800`, `0x57a6d0`).
    pub fn pc_has_action(&self, entity: usize, action: i32) -> bool {
        let want = match action {
            0..=21 => action as u32 + 1,
            23..=29 => action as u32,
            _ => return false,
        };
        self.pc_tables.get(&entity).is_some_and(|(slots, skills)| slots.contains(&want) || skills.contains(&want))
    }

    /// #125 (`FUN_00575c80`) [bin]: humans only; 1 calm, 3 seek around (soldiers), 5 flee, 7 `DEFAULT` +
    /// `SCRIPT-DRIVEN`, the rest are script errors. `GetAIState` reads the resulting main state at
    /// once (7 → 1, 5 → 6); the AI applies it after the handler.
    fn set_ai_state(&mut self, h: u32, state: i32) -> bool {
        let Some(e) = self.ent(h) else { return false };
        let kind = self.world.entities[e].kind;
        let main = match state {
            1 | 7 if kind.is_npc() => 1,
            3 if kind == EntityKind::Soldier => 3,
            5 if kind.is_npc() => 6,
            _ => {
                self.diag(format!("SetAIState({h:#x}, {state}): illegal state for {kind:?}"));
                return false;
            }
        };
        self.world.entities[e].ai_state = main;
        self.ai_state_writes.push((e, state));
        true
    }

    pub fn set_action_available(&mut self, entity: usize, action: i32, available: bool) {
        if !available {
            self.disabled_actions.entry(entity).or_default().insert(action);
        } else if let Some(s) = self.disabled_actions.get_mut(&entity) {
            s.remove(&action);
            if s.is_empty() {
                self.disabled_actions.remove(&entity);
            }
        }
    }

    /// `GetCurrentAction` (#101); 0 = none.
    pub fn current_action(&self, entity: usize) -> i32 {
        self.current_actions.get(&entity).copied().unwrap_or(0)
    }

    pub fn log_unknown_record_action(&mut self, action: i32) {
        if self.logged_record_actions.insert(action) {
            self.diag(format!("RecordAction: unmodelled script action {action}"));
        }
    }
}

part!(EngineHost {
    camera.pos, camera.moving, camera.lock, camera.zoom, camera.jumps, globals, campaign, objectives, messages,
    new_sequences, ui_events, popups, mission_end_state, end_check_requested, outcome, victory, user_locked, frozen,
    debrief_requested, ransom, blazons, world_ops, sound_events, purse, campaign_current, campaign_flag_1c0,
    game_flag_57, engine_flag_4d84, context, self_object, current_handler, tick, production, screen_effect,
    dialog_boxes, popup_serial, rng, repulsors, selected_mask, beam_me, repulsive_points, picked_up_bonuses,
    pc_tables, disabled_actions, armed_mask, current_actions, anim_replacements, carried_corpses, map_displayed,
    gate_flag_ops, target_take_ops, linked_target_patches, frozen_zones since 46 = BTreeMap::new(), camera.ramp since 55 = None,
    camera.serial since 55 = 0, stopped since 55 = Vec::new(), lock_idle since 55 = u32::MAX, placed since 55 = Vec::new(),
});

/// Entity handle for a script; 0 = NULL.
/// Whether #97, #204, #205, #230 and #231 count him in: the zone's layer, no building around him.
/// 0x57ff00 [bin]
fn in_zone(e: &Entity, zone: &super::world::Location) -> bool {
    e.area_building.is_none() && zone.holds(e.layer, e.pos)
}

fn actor(entity: Option<usize>) -> i32 {
    entity.map_or(0, |e| handle(tag::ACTOR, e) as i32)
}

fn slot_bit(pc_slot: usize) -> i32 {
    1 << pc_slot.min(30)
}

/// [`super::world::Gate::flags`] index of #182/#186 (+0x8c), #183/#187 (+0x8f), #184/#188 (+0x8e), #185/#189 (+0x8d).
const GATE_FLAG_SLOTS: [usize; 4] = [0, 3, 2, 1];

/// `GetPCType` (#256, `FUN_0057ba60`) of a profile name; -1 unknown.
pub fn pc_type(profile: &str) -> i32 {
    let p = profile.to_ascii_lowercase().replace(' ', "");
    if p.starts_with("robintown") {
        return 0;
    }
    let names = [
        "robinhood", "littlejohn", "friartuck", "stuteley", "willscarlet", "ladymarian", "merrymana", "merrymanb",
        "merrymanc",
    ];
    names.iter().position(|n| p.starts_with(n)).map_or(-1, |t| t as i32)
}

/// First step of a scroll (#18 / `RecordScrollCameraTo`) in px, `engine+0x45b0` **[bin]**.
pub const SCROLL_SPEED: f32 = 2.0;

/// Pixels of step `k` of a scroll: the table `engine+0x4818` that the constructor fills (`0x4bef7c`) **[bin]**.
pub fn scroll_ramp(k: u8) -> f32 {
    let (mut v, mut step) = (6.0f32, 0.0);
    for _ in 0..k.min(31) {
        if v as i32 & 1 == 1 {
            v += 1.0;
        }
        step = v.floor();
        if v < 31.0 {
            v *= 1.05;
        }
    }
    step
}

/// px per tick (frame `extra` of anims 6 and 10).
pub const WALK_SPEED: f32 = 4.0;
const RUN_SPEED: f32 = 7.0;

impl Movement {
    pub fn new(target: (f32, f32), style: i32, arrival: Arrival) -> Movement {
        let (speed, anim) =
            if style & 1 != 0 { (RUN_SPEED, crate::anim::ids::RUN) } else { (WALK_SPEED, crate::anim::ids::WALK) };
        Movement { target, near: 0.0, speed, anim, arrival, delegated: false, direct: false, protected: style & 2 != 0 }
    }
}

impl NativeHost for EngineHost {
    fn call(&mut self, index: u16, args: &[NativeArg]) -> Result<Value, HostError> {
        native_sig(index).ok_or_else(|| HostError(format!("unknown native #{index}")))?;
        for a in args {
            self.check_kind(index, *a);
        }
        Ok(self.dispatch(index, args))
    }

    fn submit_sequence(&mut self, sequence: Sequence) -> Result<(), HostError> {
        if sequence.steps.is_empty() {
            self.diag("launching an empty sequence");
        } else {
            self.new_sequences.push(sequence);
        }
        Ok(())
    }

    /// Game.exe: script error, dropped.
    fn on_unsequenced_record(&mut self, action: RecordedAction) -> Result<(), HostError> {
        self.diag(format!("Record* outside a sequence (dropped, as Game.exe): {action:?}"));
        Ok(())
    }

    fn enter_handler(&mut self, class_name: &str, _object_id: Option<u32>, handler_name: &str) {
        self.current_handler = format!("{class_name}.{handler_name}");
        self.self_object = self.world.entity_by_name(class_name);
    }

    /// #108 `CallFilterAIEvent(actor, p0, code)` (`0x578690`): `FUN_004032a0` on the actor's script object
    /// (`+0x108`) runs its `FilterAIEvent(p0, code)` at once; the native returns whether it gave non-zero [bin].
    fn nested_call(&mut self, index: u16, args: &[NativeArg]) -> Option<NestedCall> {
        if index != 108 {
            return None;
        }
        let e = self.ent(args.first()?.raw_u32())?;
        let class_index = self.entity_class.get(e).copied().flatten()?;
        let saved = (self.context.replace(e), self.self_object, self.current_handler.clone());
        self.nested_saved.push(saved);
        let args = args[1..].iter().map(|a| Value(a.raw_u32())).collect();
        Some(NestedCall { class_index, func_name: "FilterAIEvent", args })
    }

    /// No `FilterAIEvent` gives 0: Game.exe does not call it then (`+0x100`, `0x410892`) [bin].
    fn nested_return(&mut self, _index: u16, result: Result<Option<Value>, VmError>) -> Value {
        if let Some((context, self_object, handler)) = self.nested_saved.pop() {
            (self.context, self.self_object, self.current_handler) = (context, self_object, handler);
        }
        match result {
            Ok(v) => Value::from_i32(i32::from(v.is_some_and(|v| v.0 != 0))),
            Err(VmError::FunctionNotFound { .. }) => Value::ZERO,
            Err(err) => {
                self.diag(format!("CallFilterAIEvent: {err}"));
                Value::ZERO
            }
        }
    }
}
