//! `ScriptRuntime`: runs a mission's `.scb` against the scene, one 40 ms game tick at a time.
//!
//! Order per tick ([`ScriptRuntime::tick`], modelled on the mission update `FUN_004c6ef0`): scene → script
//! state, events of the scene (pickups, targets, ...), sequences and scripted moves, zones
//! (`FUN_0057fcc0`/`FUN_0057fdb0`), every second `Hourglass` and every 3rd `CheckVictoryCondition`,
//! queued messages, then the natives' requests and the script state → scene.

use super::host::{EngineHost, Outcome, SoundEvent, UiEvent, WALK_SPEED, WorldOp};
use super::player::{Player, anim_ticks, arrive, place_entering, step_movement};
use super::world::{AnimMode, AnimState, Arrival, Entity, EntityKind, LocationKind, Movement, World, handle, tag, unhandle};
use crate::actions::NpcState;
use crate::actions::stats::Stats;
use crate::ai::filter::EventFilter;
use crate::ai::perception::{Prism, Y_STRETCH, line_of_sight, within_listen};
use crate::ai::{ScriptWatch, with_ai};
use crate::anim;
use crate::campaign::ProductionKind;
use crate::formats::actors::ActorKind;
use crate::gamedata::GameData;
use crate::save::codec::{BinReader, BinWriter, Part, part};
use crate::scene::Scene;
use crate::ui::stats as score;
use crate::world::bonuses::{ReservePile, reserve_bonus_kind};
use crate::world::{BonusEffect, TargetEvent, bonus_effect};
use anyhow::{Context, Result};
use rhvm::{Instruction, MissionVm, Script, Value};
use std::collections::{BTreeSet, HashMap};
use std::mem::take;

/// Instructions one handler may execute before it is aborted.
const HANDLER_BUDGET: usize = 2_000_000;
/// Guards against message ping-pong.
const MAX_MESSAGES_PER_TICK: usize = 4096;
/// The longest step over the threshold of a building; anything longer is a jump to its door [eng].
const DOOR_STEP: f32 = 30.0;

/// Mission statistics, `RHMissionStat` (`0x54cf60..0x54e45b`) **[bin]**.
#[derive(Debug, Clone, Default)]
pub struct MissionCounters {
    /// Gold in `ZORG` coffers at the start (`+0x08`).
    pub money_in_coffers: u32,
    /// Gold carried by civilians & soldiers at the start (`+0x0c`).
    pub money_on_characters: u32,
    /// Hostile soldiers at the start (`+0x14`).
    pub total_enemies: u32,
    /// `0x4a5a3d`.
    pub enemies_killed: u32,
    /// Player characters (`+0x1c`, `0x493cc6`).
    pub merry_men_lost: u32,
    /// `+0x20`, `0x4a2577`.
    pub allied_soldiers_lost: u32,
    /// `(amount * 10) / 100` (`0x497a68`).
    pub coffer_score: i32,
    /// `0x497ae6`.
    pub relic_score: i32,
    /// `0x4a5a3d`.
    pub kill_score: i32,
    /// `0x49fcbb`.
    pub xp_score: i32,
    /// Entities already counted as dead.
    seen_dead: BTreeSet<usize>,
}

impl MissionCounters {
    /// Totals at mission load (`0x4c1da3`, `0x4c1e89`, `0x4c2876`).
    pub fn from_scene(scene: &Scene) -> Self {
        let mut c = Self::default();
        for b in &scene.mission.bonuses {
            if let Some(BonusEffect::AddMoney(amount)) = bonus_effect(b.kind, b.value) {
                c.money_in_coffers = c.money_in_coffers.saturating_add(amount.max(0) as u32);
            }
        }
        for a in &scene.actors {
            if matches!(a.kind, ActorKind::Civilian | ActorKind::Soldier) {
                c.money_on_characters = c.money_on_characters.saturating_add(a.wealth.into());
                c.total_enemies += u32::from(a.kind == ActorKind::Soldier && !a.ally && !a.placed_dead());
            }
        }
        c
    }
}

/// The character of `e` is dead, for the script or in the scene.
fn is_dead(e: &Entity, scene: &Scene) -> bool {
    let actions = &scene.actions;
    e.dead
        || e.sprite.is_some_and(|s| {
            if e.kind.is_pc() {
                actions.heroes.get(&s).is_some_and(|h| h.state == Some(NpcState::Dead) || h.health <= 0)
            } else {
                e.kind.is_npc() && actions.npcs.get(&s).is_some_and(|n| n.state == NpcState::Dead || n.health <= 0)
            }
        })
}

pub struct ScriptRuntime {
    pub vm: MissionVm,
    pub host: EngineHost,
    pub player: Player,
    /// Game ticks run so far.
    pub tick: u64,
    pub counters: MissionCounters,
    /// VM errors (handler aborted), most recent last.
    pub errors: Vec<String>,
    /// Close popups after this many ticks (headless runs); `None` = wait for the player.
    pub popup_auto_close: Option<u64>,
    pub handler_calls: u64,
    startup: Option<usize>,
    /// Script class bound to each entity.
    entity_class: Vec<Option<usize>>,
    /// (location index, class) of script sectors with a class.
    pub(super) zones: Vec<(usize, usize)>,
    pub(super) occupancy: Vec<BTreeSet<usize>>,
    /// Where each character on the map stood at the last zone pass.
    zone_pos: Vec<Option<(f32, f32)>>,
    zone_indoors: Vec<bool>,
    /// Carrier → the body in his arms, this tick.
    carried: HashMap<usize, usize>,
    /// (path, waypoint) → class of the RAIL waypoints with a script name (`<path>__<wp>___<id>`).
    pub(crate) waypoints: HashMap<(usize, usize), usize>,
    /// (serial, first tick) of the popup on screen.
    popup_shown: Option<(u64, u64)>,
    started: bool,
    /// Last action id reported per entity to `ActionChange`.
    actions: Vec<Option<u16>>,
    /// Entities whose script class defines `FilterAIEvent`.
    pub(crate) filter_entities: Vec<usize>,
    /// `StartUp.Finalize` already ran (`FUN_00404480`).
    pub finalized: bool,
}

/// `FilterAIEvent` while the scene steps: the VM and the host are moved in here for the step, so that the
/// AI can call the handler synchronously, as `FUN_004032a0` does from `0x410620` [bin].
struct ScriptFilter {
    vm: MissionVm,
    host: EngineHost,
    entity_class: Vec<Option<usize>>,
    tick: u64,
    calls: u64,
    errors: Vec<String>,
}

/// `args` padded / cut to the `n` parameters of a function.
fn arguments(args: &[i32], n: usize) -> Vec<Value> {
    (0..n).map(|k| Value::from_i32(args.get(k).copied().unwrap_or(0))).collect()
}

fn actor_arg(e: Option<usize>) -> i32 {
    e.map_or(0, |e| handle(tag::ACTOR, e) as i32)
}

impl EventFilter for ScriptFilter {
    /// `FilterAIEvent(P0 = source actor or 0, P1 = code)` with the NPC as context actor; a missing
    /// handler or a VM error lets the event through.
    fn filter(&mut self, npc: usize, src: Option<usize>, code: i32) -> bool {
        let world = &self.host.world;
        let Some(e) = world.entity_of_sprite(npc) else { return true };
        let Some(ci) = self.entity_class.get(e).copied().flatten() else { return true };
        let Some(func) = self.vm.script.classes[ci].func("FilterAIEvent") else { return true };
        let args = arguments(&[actor_arg(src.and_then(|s| world.entity_of_sprite(s))), code], func.nparams());
        let saved = self.host.context.replace(e);
        self.calls += 1;
        let r = self.vm.call_handler(ci, "FilterAIEvent", &args, &mut self.host, HANDLER_BUDGET);
        self.host.context = saved;
        match r {
            Ok(r) => r.return_value.is_none_or(|v| v.as_bool()),
            Err(err) => {
                self.errors.push(format!("tick {}: FilterAIEvent: {err}", self.tick));
                true
            }
        }
    }

    fn into_any(self: Box<Self>) -> Box<dyn std::any::Any> {
        self
    }
}

/// Step `scene` by one tick (`t` = the clock after the step), with the AI filters of `script`.
pub fn step_scene(scene: &mut Scene, script: Option<&mut ScriptRuntime>, t: u64) {
    match script {
        Some(rt) => rt.step_scene(scene, t),
        None => scene.step(t),
    }
}

pub(crate) fn load_script_shared(path: &std::path::Path) -> Result<Script> {
    #[cfg(test)]
    {
        use std::collections::HashMap;
        use std::path::PathBuf;
        use std::sync::{Mutex, OnceLock};
        static CACHE: OnceLock<Mutex<HashMap<PathBuf, Script>>> = OnceLock::new();
        let lock = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Some(cached) = lock.lock().unwrap().get(path) {
            return Ok(cached.clone());
        }
        let data = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        let script = Script::from_bytes(&data).with_context(|| format!("parsing {}", path.display()))?;
        lock.lock().unwrap().entry(path.to_path_buf()).or_insert_with(|| script.clone());
        return Ok(script);
    }
    #[cfg(not(test))]
    {
        let data = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        Script::from_bytes(&data).with_context(|| format!("parsing {}", path.display()))
    }
}

impl ScriptRuntime {
    /// Loads `DATA/Levels/<mission>.scb` for `scene`; `Ok(None)` if the mission has no script.
    pub fn load(gd: &GameData, scene: &Scene) -> Result<Option<ScriptRuntime>> {
        let Some(path) = gd.find(&["DATA", "Levels", &format!("{}.scb", scene.mission_name)]) else {
            return Ok(None);
        };
        let script = load_script_shared(&path)?;
        let mut rt = ScriptRuntime::new(script, scene);
        if let Ok(stats) = Stats::open_game(gd) {
            // PCs without `Hero::stats`, e.g. TOTO extra PCs.
            for &e in &rt.host.world.pcs {
                if let Some(st) = rt.host.world.entities[e].profile.as_deref().and_then(|p| stats.pc(p)) {
                    rt.host.pc_tables.entry(e).or_insert((st.slots, st.skills));
                }
            }
        }
        Ok(Some(rt))
    }

    pub fn new(script: Script, scene: &Scene) -> ScriptRuntime {
        let world = World::from_scene(scene);
        let vm = MissionVm::new(script);
        let startup = vm.startup_index();
        let mut entity_class = vec![None; world.entities.len()];
        let mut zones = Vec::new();
        for (ci, cls) in vm.script.classes.iter().enumerate().filter(|&(ci, _)| Some(ci) != startup) {
            if let Some(e) = world.entity_by_name(&cls.name) {
                entity_class[e] = Some(ci);
            } else if let Some(l) = world.locations.iter().position(|l| l.name() == Some(cls.name.as_str())) {
                zones.push((l, ci));
            }
        }
        let mut waypoints = HashMap::new();
        for (pi, path) in scene.mission.paths.iter().enumerate() {
            for (wi, wp) in path.iter().enumerate() {
                if let Some(ci) = wp.script.as_deref().and_then(|n| vm.script.class_index(n)) {
                    waypoints.insert((pi, wi), ci);
                }
            }
        }
        let mut host = EngineHost::new(world);
        host.map_size = (scene.backdrop.width as f32, scene.backdrop.height as f32);
        // The tenants move in at load, before the scripts start (`0x4c2018` → `0x57e680`) [bin].
        let cave = scene.mission.raw.iter().find(|c| c.tag == "CAVE");
        let houses = cave.map(|c| crate::ai::archery::houses(&c.data)).unwrap_or_default();
        for (building, (tenants, _)) in houses.into_iter().enumerate() {
            for entity in tenants.into_iter().map(usize::from) {
                if let Some(e) = host.world.entities.get_mut(entity).filter(|e| e.kind.is_npc()) {
                    e.area_building = Some(building);
                    host.world_ops.push(WorldOp::Tenant { entity, building });
                }
            }
        }
        for (ei, e) in host.world.entities.iter_mut().enumerate() {
            if let Some(h) = e.sprite.and_then(|s| scene.actions.heroes.get(&s)) {
                if let Some(st) = &h.stats {
                    host.pc_tables.insert(ei, (st.slots, st.skills));
                }
                // Property 0 = arrows (`0x571ff4`), used by H07's archery contest.
                e.properties.insert(0, h.arrows() as i32);
            }
        }
        let filter_entities = (0..entity_class.len())
            .filter(|&e| entity_class[e].is_some_and(|ci| vm.script.classes[ci].func("FilterAIEvent").is_some()))
            .collect();
        host.entity_class = entity_class.clone();
        // #104 asks the AI; the table is only kept for a script that calls it (none of the shipped ones).
        let calls_npc_sees = vm.script.classes.iter().flat_map(|c| &c.quads).any(|q| *q == Instruction::NativeCall(104));
        host.sight = calls_npc_sees.then(BTreeSet::new);
        ScriptRuntime {
            vm,
            host,
            player: Player::default(),
            tick: 0,
            counters: MissionCounters::from_scene(scene),
            errors: Vec::new(),
            popup_auto_close: None,
            handler_calls: 0,
            startup,
            entity_class,
            occupancy: vec![BTreeSet::new(); zones.len()],
            zones,
            zone_pos: Vec::new(),
            zone_indoors: Vec::new(),
            carried: HashMap::new(),
            waypoints,
            popup_shown: None,
            started: false,
            actions: Vec::new(),
            filter_entities,
            finalized: false,
        }
    }

    pub(crate) fn add_hero(&mut self, scene: &Scene, sprite: usize) {
        let e = self.host.world.add_hero(scene, sprite);
        self.entity_class.push(None);
        self.host.entity_class.push(None);
        if let Some(h) = scene.actions.heroes.get(&sprite) {
            if let Some(st) = &h.stats {
                self.host.pc_tables.insert(e, (st.slots, st.skills));
            }
            self.host.world.entities[e].properties.insert(0, h.arrows() as i32);
        }
    }

    /// One scene step with the NPCs' `FilterAIEvent` handlers available to the AI; use it instead of
    /// `Scene::step` whenever a script runs.
    pub fn step_scene(&mut self, scene: &mut Scene, t: u64) {
        self.sync_filtered(scene);
        scene.ai.reveals = true;
        if !self.started || scene.ai.filtered.is_empty() {
            scene.step(t);
            return;
        }
        let agent = ScriptFilter {
            vm: take(&mut self.vm),
            host: take(&mut self.host),
            entity_class: take(&mut self.entity_class),
            tick: self.tick,
            calls: 0,
            errors: Vec::new(),
        };
        scene.ai.filter.0 = Some(Box::new(agent));
        scene.step(t);
        let back = scene.ai.filter.0.take().expect("the script filter stays installed during the step");
        let back = back.into_any().downcast::<ScriptFilter>().expect("the script filter");
        let ScriptFilter { vm, host, entity_class, calls, errors, .. } = *back;
        (self.vm, self.host, self.entity_class) = (vm, host, entity_class);
        self.handler_calls += calls;
        self.errors.extend(errors);
    }

    /// `StartUp.Finalize(arg)` (`FUN_00404480`), once per mission: 0 on a won (`+0x4a52`, `0x4c7036`), 1 on a lost
    /// one (`+0x4a54`, `0x4c70c5`) [bin]. Most Emb/Tac scripts set their debrief end state there. Called on a
    /// script defeat and from `GameFlow::finish_mission` **[eng]**.
    pub fn finalize(&mut self, arg: i32) {
        if !std::mem::replace(&mut self.finalized, true) {
            self.call_startup("Finalize", &[arg]);
        }
    }

    /// `ReachPoint(actor)` of waypoint `wp` of RAIL path `path` (`FUN_004105e7` / `FUN_004ac036`).
    pub fn reach_point(&mut self, path: usize, wp: usize, actor: usize) -> Option<Value> {
        let ci = *self.waypoints.get(&(path, wp))?;
        let r = self.call(ci, "ReachPoint", &[actor_arg(Some(actor))], Some(actor));
        self.process_messages();
        r
    }

    /// Calls `handler` on class `ci` with `args` (padded/truncated to the function's parameters).
    pub fn call(&mut self, ci: usize, handler: &str, args: &[i32], context: Option<usize>) -> Option<Value> {
        let n = self.vm.script.classes.get(ci)?.func(handler)?.nparams();
        self.host.context = context;
        self.handler_calls += 1;
        let r = match self.vm.call_handler(ci, handler, &arguments(args, n), &mut self.host, HANDLER_BUDGET) {
            Ok(r) => Some(r.return_value.unwrap_or(Value::ZERO)),
            Err(e) => {
                self.errors.push(format!("tick {}: {e}", self.tick));
                None
            }
        };
        self.fire_zone_ops();
        r
    }

    /// #153 / #154 of the handler that just ran: ExitZone after taking the actor out of the zone, or
    /// EnterZone again. Game.exe runs them inside the native **[eng: after the handler]**.
    fn fire_zone_ops(&mut self) {
        for (zone, e, enter) in take(&mut self.host.zone_ops) {
            let Some(z) = self.zones.iter().position(|&(l, _)| l == zone) else { continue };
            let ci = self.zones[z].1;
            if enter {
                self.call(ci, "EnterZone", &[actor_arg(Some(e))], Some(e));
            } else if self.occupancy[z].remove(&e) {
                self.call(ci, "ExitZone", &[actor_arg(Some(e))], Some(e));
            }
        }
    }

    fn call_startup(&mut self, handler: &str, args: &[i32]) -> Option<Value> {
        self.call(self.startup?, handler, args, None)
    }

    /// Mission startup: `StartUp.Initialize`, every object's `Initialize`, `StartUp.PostInitialize`.
    pub fn start(&mut self, _scene: &Scene) {
        if std::mem::replace(&mut self.started, true) {
            return;
        }
        self.call_startup("Initialize", &[0]);
        for ci in 0..self.vm.script.classes.len() {
            if Some(ci) != self.startup {
                self.call(ci, "Initialize", &[], self.entity_of_class(ci));
            }
        }
        self.call_startup("PostInitialize", &[]);
        self.process_messages();
        self.launch_sequences();
        // Who stands in a zone at the start enters its list without an event.
        // 0x4fc7a6 [bin]
        self.update_zones(false);
    }

    fn entity_of_class(&self, ci: usize) -> Option<usize> {
        self.entity_class.iter().position(|c| *c == Some(ci))
    }

    fn launch_sequences(&mut self) {
        for s in take(&mut self.host.new_sequences) {
            place_entering(&mut self.host, &s);
            self.player.launch(s);
        }
    }

    /// Fires EnterZone / ExitZone for the characters that walked over the outline of a script zone this tick, on the
    /// zone's own layer; a carried body follows its carrier (`0x57fd7d`, `0x57fecb`). A character set down elsewhere by
    /// a script fires nothing. The first pass (`notify` false) lists who stands in each zone.
    /// 0x46c8f0 0x46cda8 0x4fc7ab [bin]
    pub(super) fn update_zones(&mut self, notify: bool) {
        let placed = take(&mut self.host.placed);
        let now: Vec<Option<(f32, f32)>> =
            self.host.world.entities.iter().map(|e| (e.kind.is_character() && e.present()).then_some(e.pos)).collect();
        let indoors: Vec<bool> = self.host.world.entities.iter().map(|e| e.area_building.is_some()).collect();
        let was_indoors = std::mem::replace(&mut self.zone_indoors, indoors.clone());
        let before = std::mem::replace(&mut self.zone_pos, now.clone());
        let walked = |i: usize| {
            let (from, to) = (before.get(i).copied().flatten()?, now[i]?);
            let (was_in, is_in) = (was_indoors.get(i).copied().unwrap_or(false), indoors[i]);
            // The steps over a threshold count like any other; indoors he is carried from door to door [eng].
            let door = was_in != is_in && (to.0 - from.0).hypot(to.1 - from.1) > DOOR_STEP;
            if door || was_in && is_in {
                return None;
            }
            if self.carried.values().any(|&body| body == i) {
                return None;
            }
            (from != to && !placed.contains(&i)).then_some((i, from, to))
        };
        if !notify {
            for z in 0..self.zones.len() {
                let loc = &self.host.world.locations[self.zones[z].0];
                let inside = |e: &crate::script::world::Entity| {
                    e.kind.is_character() && e.present() && e.area_building.is_none() && loc.holds(e.layer, e.pos)
                };
                self.occupancy[z] =
                    self.host.world.entities.iter().enumerate().filter(|(_, e)| inside(e)).map(|(i, _)| i).collect();
            }
            return;
        }
        let walkers: Vec<_> = (0..now.len()).filter_map(walked).collect();
        for z in 0..self.zones.len() {
            let (l, ci) = self.zones[z];
            // #25 takes a zone off the tracker (`0x46ea20` tests flag 8) [bin].
            if self.host.frozen_zones.contains_key(&l) {
                continue;
            }
            let loc = &self.host.world.locations[l];
            let LocationKind::Sector { poly, .. } = &loc.kind else { continue };
            // Reject distant characters before ray casting.
            let (mut x0, mut y0, mut x1, mut y1) = (i16::MAX, i16::MAX, i16::MIN, i16::MIN);
            for &(x, y) in poly {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
            let near = |p: (f32, f32)| {
                p.0 >= f32::from(x0) - 1.0 && p.0 <= f32::from(x1) + 1.0 && p.1 >= f32::from(y0) - 1.0 && p.1 <= f32::from(y1) + 1.0
            };
            let crossed: Vec<(usize, bool)> = walkers
                .iter()
                .filter(|&&(i, from, to)| self.host.world.entities[i].layer == loc.layer && (near(from) || near(to)))
                .filter_map(|&(i, from, to)| {
                    let enters = loc.contains(to);
                    (loc.contains(from) != enters).then_some((i, enters))
                })
                .collect();
            for (e, enters) in crossed {
                // A callback of another zone may have taken him away.
                if !self.host.world.entities[e].present() || self.host.placed.contains(&e) {
                    continue;
                }
                for e in std::iter::once(e).chain(self.carried.get(&e).copied()) {
                    let handler = if enters {
                        self.occupancy[z].insert(e);
                        "EnterZone"
                    } else {
                        self.occupancy[z].remove(&e);
                        "ExitZone"
                    };
                    self.call(ci, handler, &[actor_arg(Some(e))], Some(e));
                }
            }
        }
    }

    fn process_messages(&mut self) {
        let mut n = 0;
        while let Some(m) = self.host.messages.pop_front() {
            n += 1;
            if n > MAX_MESSAGES_PER_TICK {
                self.errors.push(format!("tick {}: message flood, {} dropped", self.tick, self.host.messages.len() + 1));
                self.host.messages.clear();
                break;
            }
            let ci = match m.target {
                None => self.startup,
                Some(e) => self.entity_class.get(e).copied().flatten(),
            };
            match ci {
                Some(ci) => {
                    self.call(ci, "ProcessMessage", &[m.msg, m.a1, m.a2], m.target);
                }
                None => self.host.diag(format!("message {} to actor {:?} without script class", m.msg, m.target)),
            }
            if take(&mut self.host.debrief_requested) {
                self.call_startup("Debrief", &[]);
            }
        }
    }

    /// H04 adds the vestry clue but never closes it. Credit a hero emerging
    /// from the other end of the passage, in either direction [eng].
    fn check_secret_passage(&mut self, scene: &Scene) {
        if !scene.mission_name.eq_ignore_ascii_case("H04_Lei_VL")
            || !self.host.objectives.iter().any(|o| o.text == 7 && !o.done)
        {
            return;
        }
        let Some(nav) = &scene.nav else { return };
        let (Some(&Some(house)), Some(&Some(vestry))) = (nav.door_links.get(25), nav.door_links.get(26)) else {
            return;
        };
        for sp in &scene.sprites {
            if sp.kind != crate::scene::SpriteKind::Hero { continue }
            let Some(m) = sp.motion.as_deref() else { continue };
            if m.climb.vis_change != Some(true) { continue }
            let Some(t) = &m.climb.transit else { continue };
            // Link ids are on the departing path points. Ignore the current exit.
            let Some(before) = m.path.get(..t.end_idx().saturating_sub(1)) else { continue };
            let entry = before.iter().rev().find_map(|p| p.link);
            if (entry, t.link) == (Some(house), vestry) || (entry, t.link) == (Some(vestry), house) {
                self.host.complete_objective(7);
                break;
            }
        }
    }

    /// One game tick (40 ms), with the scene clock equal to [`Self::tick`] (both start at 0).
    pub fn tick(&mut self, scene: &mut Scene) {
        self.start(scene);
        self.host.tick = self.tick;
        self.sync_actions(scene);
        self.sync_from_scene(scene);
        self.sync_profile_values(scene);
        self.sync_ai(scene);
        self.action_changes();
        self.spy_unblips(scene);
        self.update_hero_sight_unblips(scene);
        self.scrolls_taken(scene);
        self.bonuses_taken(scene);
        self.targets_activated(scene);
        self.check_secret_passage(scene);
        // Before the sequences step (`0x4c71af`, `0x4c7619`), so a timer it records starts now [bin].
        if self.tick.is_multiple_of(anim::TICKS_PER_SECOND) {
            let sec = (self.tick / anim::TICKS_PER_SECOND) as i32;
            self.call_startup("Hourglass", &[sec]);
            for ci in 0..self.vm.script.classes.len() {
                if Some(ci) == self.startup || self.vm.script.classes[ci].func("Hourglass").is_none() {
                    continue;
                }
                let ent = self.entity_of_class(ci);
                if ent.is_none_or(|e| self.host.world.entities[e].active) {
                    self.call(ci, "Hourglass", &[], ent);
                }
            }
            if sec % 3 == 0 || take(&mut self.host.end_check_requested) {
                let r = self.call_startup("CheckVictoryCondition", &[sec]);
                match r.map(|v| v.as_i32()) {
                    // `0x4c7215..0x4c7243`; `GameFlow::mission_end` picks `FUN_004e3220`'s `show`.
                    Some(1) => self.host.outcome = self.host.outcome.or(Some(Outcome::Victory)),
                    // `FUN_004e3260` still sees `+0x4a50`: won (`+0x4a52`).
                    Some(2) if self.host.outcome == Some(Outcome::Victory) => self.host.victory.end = true,
                    Some(2) if self.host.outcome.is_none() => {
                        self.host.outcome = Some(Outcome::Defeat);
                        self.finalize(1);
                    }
                    _ => {}
                }
            }
        }
        self.launch_sequences();
        self.player.tick(&mut self.host, scene);
        for e in &mut self.host.world.entities {
            if let (Some((kind, ticks)), Some(sprite)) = (e.emoticon.take(), e.sprite) {
                scene.ai.set_marker(sprite, kind.try_into().unwrap_or(0), ticks.max(0) as u64);
            }
        }
        // Heroes' walks start on the pathfinder at once: a first step straight at the goal could leave the walk area or
        // the door he is in (H10's `ZoneOnlyRobin02` then sent him out for ever).
        self.delegate_moves(scene);
        step_movement(&mut self.host);
        let world = &self.host.world;
        self.carried = scene.actions.heroes.iter()
            .filter_map(|(&h, a)| Some((world.entity_of_sprite(h)?, world.entity_of_sprite(a.carrying?)?)))
            .collect();
        self.update_zones(true);
        // EnterZone can record an immediate message which tests the same polygon
        // again (EmbTut pits). Start these sequences before the next movement
        // tick, while the triggering character is still inside [eng].
        if !self.host.new_sequences.is_empty() {
            let first = self.player.running.len();
            self.launch_sequences();
            self.player.tick_from(first, &mut self.host, scene);
        }
        if take(&mut self.host.debrief_requested) {
            self.call_startup("Debrief", &[]);
        }
        self.process_messages();
        self.launch_sequences();
        self.auto_close_popup();
        self.delegate_moves(scene);
        self.apply_world_ops(scene);
        self.apply_ai_state_writes(scene);
        if let Some(range) = self.host.sight_range.take() {
            scene.ai.set_sight_range(range);
        }
        self.drop_carried_scrolls(scene);
        self.sync_beggars(scene);
        self.step_spars(scene);
        self.apply(scene);
        self.sync_reserve(scene);
        self.release_idle_npcs(scene);
        self.sync_money_to_scene(scene);
        self.update_counters(scene);
        self.tick += 1;
    }

    /// Sherwood reserve piles (`RHSectorProduction`): once #199/#200 named the spawn points, lays out each
    /// item sector's stock (`0x580b70`) and the relics (`0x580e80`); then keeps the leaving recount (`0x580430`)
    /// in the HQ link for `Campaign::absorb` **[bin]**.
    fn sync_reserve(&mut self, scene: &mut Scene) {
        let host = &mut self.host;
        if !host.hq.in_hq {
            return;
        }
        let bonuses = &mut scene.world.bonuses;
        if !bonuses.reserve_spawned() && !host.production.is_empty() {
            let place = |&h: &u32| host.world.locations.get(unhandle(h, tag::LOCATION)?).map(|l| (l.pos, l.layer));
            let places = |points: &[u32]| points.iter().filter_map(place).collect::<Vec<_>>();
            let piles: Vec<ReservePile> = host
                .production
                .iter()
                .filter_map(|(&sector, (_, _, points))| {
                    let kind = ProductionKind::from_index(usize::try_from(sector).ok()?)?;
                    let stock = *host.hq.reserve.get(kind as usize)?;
                    Some(ReservePile { kind: reserve_bonus_kind(kind.item_id()?)?, stock, points: places(points) })
                })
                .collect();
            bonuses.spawn_reserve(&piles, &mut scene.sprites);
            let trophies = host.production.get(&(ProductionKind::Trophies as i32));
            let trophies = trophies.map(|(_, _, points)| places(points)).unwrap_or_default();
            bonuses.spawn_trophies(&host.hq.relics, &trophies, &mut scene.sprites);
        }
        if bonuses.reserve_spawned() {
            let left = bonuses.reserve_left();
            let items = ProductionKind::ALL.iter().filter(|k| k.is_item());
            let left_of = |k: &ProductionKind| {
                k.item_id().and_then(reserve_bonus_kind).map_or(0, |b| left[usize::from(b)])
            };
            host.hq.reserve_left = Some(items.map(left_of).collect());
        }
    }

    /// Deaths and hero level-ups since the last call (`0x493cc6`, `0x4a2577`, `0x4a5a3d`, `0x49fcbb`) **[bin]**.
    pub fn update_counters(&mut self, scene: &Scene) {
        let c = &mut self.counters;
        for (ei, e) in self.host.world.entities.iter().enumerate() {
            if e.placed_dead || !(e.kind == EntityKind::Soldier || e.kind.is_pc())
                || !is_dead(e, scene) || !c.seen_dead.insert(ei)
            {
                continue;
            }
            if e.kind.is_pc() {
                c.merry_men_lost += 1;
            } else if e.ally {
                c.allied_soldiers_lost += 1;
            } else {
                c.enemies_killed += 1;
                c.kill_score += score::SCORE_ENEMY_KILLED;
            }
        }
        // Only in-mission experience (`0x49fc80`); #242 writes the levels directly (`0x51d540`) [bin].
        c.xp_score = i32::try_from(scene.actions.level_ups).unwrap_or(i32::MAX / 2) * score::SCORE_LEVEL_UP_BONUS;
    }

    /// The end-of-mission statistics (`FUN_004e3260`) **[bin]**. Call before `GameFlow::absorb_script` drains
    /// `host.purse` / `host.hq`.
    pub fn collect_mission_stats(
        &mut self,
        scene: &Scene,
        outcome: Outcome,
        is_ambush: bool,
        victory_recruits: u32,
    ) -> score::MissionStats {
        self.update_counters(scene);
        let (c, w) = (&self.counters, &self.host.world);
        let mut total_enemies = 0u32;
        let mut enemies_killed = 0u32;
        let mut enemies_neutralized = 0u32;
        for e in w.entities.iter().filter(|e| e.kind == EntityKind::Soldier && !e.ally && !e.placed_dead) {
            total_enemies += 1;
            if is_dead(e, scene) {
                enemies_killed += 1;
            } else {
                let npc = e.sprite.and_then(|s| scene.actions.npcs.get(&s));
                let down = npc.is_some_and(|n| n.tied || matches!(n.state, NpcState::KnockedOut { .. }));
                enemies_neutralized += u32::from(e.ko || e.tied || down);
            }
        }
        if total_enemies == 0 {
            (total_enemies, enemies_killed) = (c.total_enemies, c.enemies_killed);
        }

        // `0x450b60` + `0x4e3260` [bin].
        let mut mission_score = c.kill_score + c.coffer_score + c.relic_score + c.xp_score;
        let won = outcome == Outcome::Victory;
        if won {
            mission_score += enemies_neutralized as i32 * score::SCORE_ENEMY_NEUTRALIZED;
            if !is_ambush {
                mission_score += score::SCORE_MISSION_WIN_BONUS;
            }
        }

        // Named PCs recruited by #232, except the dead (`0x493ce3`).
        let died = |p: u32| w.entities.iter().any(|e| e.kind.is_pc() && e.dead && e.pc_index() == Some(p));
        let mut joined_profiles = Vec::new();
        for &p in &self.host.hq.gang_added {
            if !died(p) && !joined_profiles.contains(&p) {
                joined_profiles.push(p);
            }
        }

        score::MissionStats {
            outcome,
            money_raised: self.host.purse,
            money_in_coffers: c.money_in_coffers,
            money_on_characters: c.money_on_characters,
            lives_spared: total_enemies.saturating_sub(enemies_killed),
            total_enemies,
            enemies_killed,
            enemies_neutralized,
            new_men_recruited: if won { victory_recruits } else { 0 },
            merry_men_lost: c.merry_men_lost,
            allied_soldiers_lost: c.allied_soldiers_lost,
            mission_score,
            duration_secs: (self.tick / anim::TICKS_PER_SECOND) as u32,
            joined_profiles,
            campaign_total_score: None,
            campaign_spared_pct: None,
            campaign_total_duration_secs: None,
        }
    }

    /// Scrolls picked up this tick: `IsTaken(hero)` (`FUN_004ba4e0`, sound 0xc0); a zero result leaves the
    /// scroll on the map. Without a script class the world module's default stays (Game.exe: the scroll stays).
    fn scrolls_taken(&mut self, scene: &mut Scene) {
        for ev in scene.drain_scroll_events() {
            let crate::world::ScrollEvent::Collected { scroll, hero, .. } = ev;
            let Some(se) = self.host.world.slot_entity(EntityKind::Scroll, scroll) else { continue };
            let pos = self.host.world.entities[se].pos;
            self.host.sound_events.push(SoundEvent::Effect { id: 0xc0, pos: Some(pos) });
            self.host.world.entities[se].scroll_status = 3;
            let Some(ci) = self.entity_class[se] else { continue };
            let he = self.host.world.entity_of_sprite(hero);
            let taken = self.call(ci, "IsTaken", &[actor_arg(he)], he).is_some_and(|v| v.as_bool());
            if taken {
                // After whatever status the handler set (`0x4ba534`) [bin].
                self.host.world_ops.retain(|op| !matches!(op, WorldOp::ScrollStatus { scroll: s, .. } if *s == scroll));
                self.host.world.entities[se].scroll_status = 2;
            }
            scene.world.scrolls.set_taken(scroll, taken, &mut scene.sprites);
        }
    }

    /// Bonuses picked up this tick: for #235, the purse (`FUN_00450b60(1, amount)`) and the score.
    fn bonuses_taken(&mut self, scene: &mut Scene) {
        for ev in scene.drain_bonus_events() {
            let crate::world::BonusEvent::Collected { bonus, kind, value, .. } = ev;
            match bonus_effect(kind, value) {
                Some(BonusEffect::AddMoney(amount)) => {
                    self.host.purse += amount;
                    // A dropped coin pays its gold and no score (`0x497a07`) [bin].
                    if !scene.world.bonuses.is_dynamic(bonus) {
                        self.counters.coffer_score += score::coffer_score(amount);
                    }
                }
                Some(BonusEffect::Relic(_)) => self.counters.relic_score += score::SCORE_RELIC_BONUS,
                _ => {}
            }
            self.host.picked_up_bonuses.extend(self.host.world.slot_entity(EntityKind::Bonus, bonus));
        }
    }

    /// `BOOM` targets hit or used this tick: `ActivatedBy*(hero)` of their class (`RHElementTarget::HandleEvent`,
    /// `0x4bc1d0..0x4bc374`, `0x4bae60`).
    fn targets_activated(&mut self, scene: &mut Scene) {
        for ev in scene.world.targets.drain_events() {
            let mut fallback = None;
            let (target, hero, handler) = match ev {
                TargetEvent::Arrow { target, hero } => (target, hero, "ActivatedByArrow"),
                TargetEvent::Stone { target, hero } => (target, hero, "ActivatedByStone"),
                TargetEvent::Apple { target, hero } => (target, hero, "ActivatedByApple"),
                TargetEvent::Heal { target, hero } => (target, hero, "ActivatedByHeal"),
                TargetEvent::Listen { target, hero } => (target, hero, "ActivatedByListenable"),
                TargetEvent::Interact { target, hero, kind } => {
                    // He turns to it first (`0x4bb4c9`) [bin].
                    let face = scene.world.targets.targets.get(target).and_then(|t| t.sprite);
                    scene.play_hero_action(hero, kind.hero_action(), face);
                    if kind == crate::world::TargetInteractKind::Search {
                        fallback = Some("ActivatedBySearch");
                    }
                    (target, hero, kind.script_handler())
                }
            };
            let Some(te) = self.host.world.slot_entity(EntityKind::Target, target) else { continue };
            // The linked patches/elements (#263) go on even without a handler.
            for &le in self.host.linked_target_patches.get(&te).into_iter().flatten() {
                let Some(en) = self.host.world.entities.get_mut(le).filter(|e| e.kind.is_anim()) else { continue };
                en.active = true;
                if en.kind == EntityKind::Patch {
                    scene.set_patch_active(en.slot, true, self.tick);
                }
            }
            let Some(ci) = self.entity_class[te] else { continue };
            let class = &self.vm.script.classes[ci];
            if let Some(name) = [Some(handler), fallback].into_iter().flatten().find(|n| class.func(n).is_some()) {
                let he = self.host.world.entity_of_sprite(hero);
                self.call(ci, name, &[actor_arg(he)], he);
            }
        }
    }

    /// Apply the natives' requests to the scene.
    fn apply_world_ops(&mut self, scene: &mut Scene) {
        for op in take(&mut self.host.world_ops) {
            let sprite = |entity: usize| self.host.world.entities[entity].sprite;
            match op {
                WorldOp::Pain { entity, health, ko } => {
                    if let Some(s) = sprite(entity) {
                        scene.on_hit(s, None, crate::actions::Hit { health, ko });
                    }
                }
                WorldOp::Patch { patch, active: true } => {
                    scene.activate_patch(patch, self.tick);
                }
                WorldOp::Patch { patch, active: false } => {
                    scene.set_patch_active(patch, false, self.tick);
                }
                WorldOp::PatchAnim { patch, active } => {
                    scene.set_patch_anim_active(patch, active);
                }
                WorldOp::PatchFlagC { patch, value } => {
                    scene.set_patch_flag_c(patch, value);
                }
                WorldOp::Door { gate, open } => {
                    scene.set_gate_open(gate, open);
                }
                WorldOp::ScrollStatus { scroll, status } => {
                    scene.world.scrolls.set_status(scroll, status, &mut scene.sprites);
                }
                WorldOp::Noise { pos, area, layer, radius } => {
                    // `FUN_0048ce80` lifts `(pos, area, layer)` to get `z` [bin].
                    use crate::actions::{Noise, noise_type as nt};
                    let game_type = if radius > 400.0 { nt::SCRIPT_500 } else { nt::SCRIPT_400 };
                    let z = scene.height_at(pos, area, layer);
                    scene.actions.stimuli.noises.push(Noise { pos, z, radius, source: usize::MAX, game_type });
                }
                // Older saves only: `StareAt*` no longer queues it (`0x486f50` is empty) [bin].
                WorldOp::Stare { .. } => {}
                WorldOp::AlertPath { entity } => {
                    if let Some(s) = sprite(entity) {
                        with_ai(scene, |ai, scene| ai.switch_to_alert_path(scene, s));
                    }
                }
                WorldOp::AbortOrder { entity } => {
                    // A walk a sequence gave him since stays.
                    if let Some(s) = sprite(entity).filter(|_| self.host.world.entities[entity].moving.is_none()) {
                        // A hero's attack or pick-up on the way ends too (`0x46bcb0`) [bin].
                        scene.cancel_actions(&[s]);
                        scene.world.targets.cancel_pending(Some(s));
                        scene.order_stop(&[s]);
                    }
                }
                WorldOp::House { entity, building } => {
                    if let Some(s) = sprite(entity) {
                        scene.put_in_building(s, building);
                    }
                }
                WorldOp::Tenant { entity, building } => {
                    if let Some(s) = sprite(entity).filter(|&s| scene.put_in_building(s, building)) {
                        scene.ai.stay_home(s);
                    }
                }
                WorldOp::Unlocked { entity } => {
                    if let Some(s) = sprite(entity).filter(|_| !self.host.world.entities[entity].ai_locked) {
                        with_ai(scene, |ai, scene| ai.unlocked_indoors(scene, s));
                    }
                }
                // Carts keep their mover at `+0x50` too (`0x4ab6aa`, `0x4ab6e7`): one rolls on from the new spot to its
                // next RAIL point [bin]. Scrolls are moved where the pickup looks for them.
                WorldOp::Place { entity, pos, area, layer } => {
                    let en = &self.host.world.entities[entity];
                    match en.kind {
                        EntityKind::Cart => {
                            if let Some(c) = scene.world.carts.carts.get_mut(en.slot) {
                                c.relocate(pos, &mut scene.sprites);
                            }
                        }
                        EntityKind::Scroll => {
                            let shown = en.sprite.and_then(|s| scene.sprites.get(s)).is_none_or(|sp| !sp.hidden);
                            scene.world.scrolls.place(en.slot, pos, shown, &mut scene.sprites);
                        }
                        _ => {
                            if let Some(s) = en.sprite {
                                scene.relocate(s, pos, area, layer);
                            }
                        }
                    }
                }
            }
        }
        let trainers = self.host.world.entities.iter().filter(|e| e.combat_trainer);
        scene.actions.invulnerable.extend(trainers.filter_map(|e| e.sprite));
        for (gate, slot, value) in take(&mut self.host.gate_flag_ops) {
            scene.world.patches.set_gate_flag(gate, slot, value, scene.nav.as_mut());
        }
        for target in take(&mut self.host.target_take_ops) {
            scene.world.targets.toggle_take_target(target);
        }
        let points = self.host.repulsive_points.values();
        scene.repulsive_points = points.map(|rp| (rp.pos, rp.radius, rp.strength, rp.kind)).collect();
    }

    /// Values natives read from the scene: difficulty (#238), soldier ranks (#141) and, for a script that calls
    /// #104, who sees whom (`FUN_00489680` through [`crate::ai::Ai::visibility`]).
    fn sync_profile_values(&mut self, scene: &Scene) {
        let host = &mut self.host;
        host.difficulty = scene.actions.difficulty;
        host.soldier_ranks.clear();
        let mut npcs = Vec::new();
        let mut humans = Vec::new();
        for (e, en) in host.world.entities.iter().enumerate() {
            let Some(s) = en.sprite.filter(|_| en.kind.is_character()) else { continue };
            if en.kind == EntityKind::Soldier {
                host.soldier_ranks.insert(e, scene.soldier_ai_role(s) as i32);
            }
            if let Some(i) = scene.ai.npc_of(s).filter(|_| en.kind.is_npc()) {
                npcs.push((e, i));
            }
            if en.present() {
                humans.push((e, s));
            }
        }
        if let Some(sight) = host.sight.as_mut() {
            sight.clear();
            for &(npc, i) in &npcs {
                for &(human, s) in humans.iter().filter(|&&(h, _)| h != npc) {
                    if scene.ai.visibility(scene, i, s) > 0.0 {
                        sight.insert((npc, human));
                    }
                }
            }
        }
    }

    /// `SetAIState` (#125) requests of this tick's handlers and of the filters during the scene step.
    fn apply_ai_state_writes(&mut self, scene: &mut Scene) {
        for (e, state) in take(&mut self.host.ai_state_writes) {
            let Some(s) = self.host.world.entities.get(e).and_then(|en| en.sprite) else { continue };
            if !with_ai(scene, |ai, scene| ai.script_set_state(scene, s, state, self.tick)) {
                self.host.diag(format!("SetAIState({e}, {state}): no AI"));
            }
        }
    }

    /// Scrolls carried by NPCs are hidden; when the carrier goes down the scroll drops where it stands **[eng]**
    /// (Game.exe keeps it on the carrier: nothing but `0x48ec00` and the loader writes `+0x500`).
    fn drop_carried_scrolls(&mut self, scene: &mut Scene) {
        let w = &mut self.host.world;
        for i in 0..w.entities.len() {
            let carrier = &mut w.entities[i];
            let Some(se) = carrier.carried_scroll else { continue };
            let down = carrier.hs() || !carrier.present();
            let pos = carrier.pos;
            if down {
                carrier.carried_scroll = None;
            }
            w.entities[se].pos = pos;
            scene.world.scrolls.place(w.entities[se].slot, pos, down, &mut scene.sprites);
        }
    }

    /// Beggars (`crate::world::beggars`): which NPCs hold a scroll (`+0x500`), and the statuses a sale revealed.
    fn sync_beggars(&mut self, scene: &mut Scene) {
        let w = &mut self.host.world;
        let beggars = &mut scene.world.beggars;
        for (scroll, status) in take(&mut beggars.script_sync) {
            if let Some(e) = w.slot_entity(EntityKind::Scroll, scroll) {
                w.entities[e].scroll_status = status as i32;
            }
        }
        let carriers: Vec<_> =
            w.entities.iter().filter_map(|e| Some((e.sprite, w.entities[e.carried_scroll?].slot))).collect();
        beggars.holding = carriers.iter().filter_map(|c| c.0).collect();
        beggars.carried_scrolls = carriers.iter().map(|c| c.1).collect();
        beggars.held = carriers.iter().filter_map(|&(s, slot)| Some((s?, slot))).collect();
    }

    pub fn take_sound_events(&mut self) -> Vec<SoundEvent> {
        take(&mut self.host.sound_events)
    }

    /// Thefts, combat states and current actions of `Scene::actions` → host.
    fn sync_actions(&mut self, scene: &mut Scene) {
        for (sprite, amount) in take(&mut scene.actions.stolen) {
            if let Some(e) = self.host.world.entities.iter_mut().find(|e| e.sprite == Some(sprite)) {
                let taken = take(&mut e.money);
                let delta = if taken > 0 { taken } else { amount };
                self.host.purse += delta;
                if delta != amount {
                    scene.actions.purse = scene.actions.purse.saturating_add(delta - amount);
                }
            } else {
                self.host.purse += amount;
            }
        }
        // Beggar alms `-10`, soldier coin pickup `+10`; `sync_money_to_scene` pushes `e.money` back.
        for (sprite, delta) in take(&mut scene.actions.npc_money_deltas) {
            if let Some(e) = self.host.world.entities.iter_mut().find(|e| e.sprite == Some(sprite)) {
                e.money = e.money.saturating_add(delta).max(0);
            }
        }
        let mut felled = Vec::new();
        for (ei, e) in self.host.world.entities.iter_mut().enumerate() {
            let Some(s) = e.sprite else { continue };
            let state = if let Some(n) = scene.actions.npcs.get(&s) {
                let fell = match n.state {
                    NpcState::Dead => !e.dead && !e.ko,
                    NpcState::KnockedOut { .. } => !e.ko,
                    NpcState::Active => e.scripted && (scene.npc_floored(s) || n.netted.is_some()),
                };
                if fell {
                    felled.push(ei);
                }
                e.tied = n.tied;
                // 2 = life, 3 = concussion (`FUN_00571fb0`).
                e.properties.insert(2, n.health);
                e.properties.insert(3, i32::from(n.ko_meter));
                Some(n.state)
            } else if let Some(h) = scene.actions.heroes.get(&s) {
                e.properties.insert(2, h.health);
                e.properties.insert(3, i32::from(h.ko_meter));
                e.properties.insert(0, h.arrows() as i32);
                h.state
            } else {
                None
            };
            if let Some(state) = state {
                e.dead |= state == NpcState::Dead;
                e.ko = matches!(state, NpcState::KnockedOut { .. });
            }
        }
        // A blow replaces whatever the script had the character doing (S02's officer 109).
        for ei in felled {
            self.interrupt(ei);
        }
        for (ei, e) in self.host.world.entities.iter_mut().enumerate() {
            let Some(s) = e.sprite else { continue };
            let Some(sp) = scene.sprites.get(s) else { continue };
            // `Some(running)` while moving.
            let gait = match sp.motion.as_deref() {
                Some(m) => m.is_moving().then_some(m.running),
                None => e.moving.map(|m| m.speed > WALK_SPEED),
            };
            if sp.motion.is_some() || e.moving.is_some() {
                e.action_state = match (gait, scene.crouched(s)) {
                    (None, false) => 1,
                    (Some(false), false) => 2,
                    (Some(true), false) => 3,
                    (Some(false), true) => 8,
                    (Some(true), true) => 9,
                    (None, true) => 10,
                };
            }
            let walking = sp.motion.as_deref().is_some_and(|m| m.is_moving());
            let hero = if e.kind.is_pc() { scene.actions.heroes.get(&s) } else { None };
            let action = match hero.and_then(|h| h.action()).or(e.anim.map(|a| a.id)) {
                Some(id) => id,
                None if e.kind.is_pc() && !walking => 0,
                // `MakeRandomSwordTraining` (`sherwood.scb`) starts a bout only while `GetAction(trainer) == 54`
                // (`0x4423c4` → `0x42a5ea` order `0x36` = 54 in Game.exe [bin]; animation-only here [eng]).
                None if e.kind.is_npc() && e.combat_trainer && e.moving.is_none() && !walking => SPAR_STANCE,
                None if !walking && sp.anim == anim::ids::STAND => 0,
                None => sp.anim,
            };
            if action == 0 {
                self.host.current_actions.remove(&ei);
            } else {
                self.host.current_actions.insert(ei, i32::from(action));
            }
        }
    }

    /// Money (property 1, #229), arrows (property 0) and life / concussion set by the script → scene.
    fn sync_money_to_scene(&mut self, scene: &mut Scene) {
        let actions = &mut scene.actions;
        actions.purse = actions.purse.saturating_add(take(&mut self.host.confiscated_purse));
        // `FUN_00572300` → human vfunc `+0xd4` = `FUN_00482150` [bin]: nothing for the dead (`+0x48`); the life is set
        // as given (the Sheriff's duel life 250 is above his maximum; negative → 0), and a life of 0 kills (`+0x5c`).
        let mut killed = Vec::new();
        for (ei, property, v) in take(&mut self.host.vital_writes) {
            let Some(s) = self.host.world.entities.get(ei).and_then(|e| e.sprite) else { continue };
            let (state, health, ko_meter) = if let Some(n) = actions.npcs.get_mut(&s) {
                (Some(n.state), &mut n.health, &mut n.ko_meter)
            } else if let Some(h) = actions.heroes.get_mut(&s) {
                (h.state, &mut h.health, &mut h.ko_meter)
            } else {
                continue;
            };
            if state == Some(NpcState::Dead) {
                continue;
            }
            if property == 2 && v <= 0 {
                killed.push((s, (*health).max(1)));
            } else if property == 2 {
                *health = v;
            } else {
                *ko_meter = v.clamp(0, 300) as u16;
            }
        }
        for (s, life) in killed {
            let hit = crate::actions::Hit { health: life.min(i32::from(u16::MAX)) as u16, ko: 0 };
            if scene.actions.npcs.contains_key(&s) {
                scene.on_npc_hit(s, None, hit);
            } else {
                scene.on_hero_hit(s, None, hit);
            }
        }
        let actions = &mut scene.actions;
        for e in &self.host.world.entities {
            let Some(s) = e.sprite else { continue };
            if let Some(n) = actions.npcs.get_mut(&s) {
                n.money = e.money;
            }
            if let Some(h) = actions.heroes.get_mut(&s)
                && let Some(&v) = e.properties.get(&0)
                && let Some(slot) = h.stats.as_ref().and_then(|st| st.slots.iter().position(|&id| id == 1))
            {
                h.ammo[slot] = v.max(0) as u16;
            }
        }
    }

    /// `ActionChange(new, previous)` (`FUN_00403190` ← `FUN_00464230` `0x4644f4`) [bin], when the action id (the
    /// anim id, element `+0x24`) differs from the last one reported (`+0x10c`). Compared once
    /// per tick, as in Game.exe (`0x4644a2`).
    fn action_changes(&mut self) {
        self.actions.resize(self.actions.len().max(self.host.world.entities.len()), None);
        for e in 0..self.host.world.entities.len() {
            let Some(ci) = self.entity_class[e] else { continue };
            if self.vm.script.classes[ci].func("ActionChange").is_none() {
                continue;
            }
            let en = &self.host.world.entities[e];
            if en.sprite.is_none() || !en.present() {
                // Forget the last report, so that a re-activated character does not fire against it.
                self.actions[e] = None;
                continue;
            }
            // A standing character reports 0 like #101: `sherwood.scb` tests `GetAction(pc) != 0`; 283 (`0x11b`)
            // is only for a character without any element (`0x578060`) [bin].
            let now = u16::try_from(self.host.current_action(e)).unwrap_or(0);
            if let Some(prev) = self.actions[e].replace(now)
                && prev != now
            {
                self.call(ci, "ActionChange", &[i32::from(now), i32::from(prev)], Some(e));
            }
        }
    }

    /// Sprites of the NPCs with a `FilterAIEvent` handler, for the AI.
    fn sync_filtered(&self, scene: &mut Scene) {
        scene.ai.filtered = self.filter_entities.iter().filter_map(|&e| self.host.world.entities[e].sprite).collect();
    }

    /// Locks the AI of the NPCs the scripts hold, hands over path and squad changes, reads the AI state back and
    /// runs `ReachPoint` of the scripted waypoints.
    fn sync_ai(&mut self, scene: &mut Scene) {
        self.sync_filtered(scene);
        for s in scene.ai.take_script_breaks() {
            let e = self.host.world.entity_of_sprite(s);
            if let Some(e) = e.filter(|&e| !self.host.world.entities[e].ai_locked) {
                self.interrupt(e);
            }
        }
        for e in &self.host.world.entities {
            let Some(s) = e.sprite else { continue };
            let able = e.present() && !e.hs();
            let held = e.ai_locked || e.scripted || e.moving.is_some() || !able;
            scene.ai.set_locked(s, held);
            scene.ai.set_attentive(s, e.attentive);
            let watch = if e.ai_locked {
                if e.ai_lock_queues { ScriptWatch::Queue } else { ScriptWatch::Drop }
            } else if e.moving.is_some() {
                // Walking in under a script: he reacts on arrival [eng: he may still be off the map].
                ScriptWatch::Walk
            } else {
                ScriptWatch::React
            };
            scene.ai.set_script_watch(s, (held && able).then_some(watch));
            scene.ai.set_invisible(s, e.invisible);
            if let Some(p) = e.path.map(usize::from).filter(|&p| scene.ai.patrol_path(s) != Some(p)) {
                with_ai(scene, |ai, scene| ai.set_patrol_path(scene, s, p));
            }
        }
        for (e, posture) in take(&mut self.host.posture_changes) {
            if let Some(s) = self.host.world.entities.get(e).and_then(|e| e.sprite) {
                scene.set_script_posture(s, posture);
            }
        }
        for (chief, man) in take(&mut self.host.squad_changes) {
            let sprite = |e: usize| self.host.world.entities[e].sprite;
            let Some(c) = sprite(chief) else { continue };
            with_ai(scene, |ai, scene| match man.map(sprite) {
                Some(Some(m)) => ai.add_subordinate(scene, c, m),
                Some(None) => {}
                None => ai.remove_subordinates(scene, c),
            });
        }
        for e in &mut self.host.world.entities {
            if let Some((alert, state)) = e.sprite.and_then(|s| scene.ai.script_state(s)) {
                (e.alert, e.ai_state) = (alert, state);
            }
        }
        for ev in &scene.ai.events {
            if let crate::ai::AiEvent::ReachPoint { sprite, path, wp } = *ev
                && let Some(e) = self.host.world.entity_of_sprite(sprite)
            {
                self.reach_point(path, wp, e);
            }
        }
    }

    /// Marian's listen (`0x496510` case 0x39): reveals civilians and soldiers within 750 iso px of her
    /// (`FUN_004a05f0`, no line of sight) [bin].
    fn spy_unblips(&mut self, scene: &mut Scene) {
        for h in scene.take_spy_reveals() {
            let hp = scene.ai.point3(scene, h);
            for e in self.host.world.entities.iter_mut().filter(|e| e.blipped && e.present() && e.kind.is_npc()) {
                let Some(si) = e.sprite else { continue };
                if within_listen(hp, scene.ai.point3(scene, si), crate::actions::disguise::LISTEN_RANGE) {
                    e.blipped = false;
                }
            }
        }
    }

    /// Reveals NPCs in line of sight of an active hero (`FUN_00487df5..0x487f06` → `FUN_004a0a30`) [obs], each
    /// every 16 ticks; allied soldiers at once (`0x487e52`).
    fn update_hero_sight_unblips(&mut self, scene: &Scene) {
        if scene.level.forest {
            return;
        }
        let tick = self.tick as usize;
        let due = |ei: usize, e: &Entity| {
            e.blipped && e.present() && e.kind.is_npc() && (ei + tick).is_multiple_of(16)
        };
        let w = &mut self.host.world;
        if !w.entities.iter().enumerate().any(|(ei, e)| due(ei, e)) {
            return;
        }
        let base_range: f32 = if scene.mission.mode & 6 != 0 { 300.0 } else { 400.0 };
        let cart_prisms: Vec<Prism> = scene.world.carts.sight_obstacles().iter().map(Prism::new).collect();
        let difficulty = match scene.difficulty() {
            0 => 1.3,
            2 => 0.7,
            _ => 1.0,
        };
        // `0x487eba` / `0x487d81`: nobody hidden or inside a closed building reveals or is revealed [bin].
        let in_sight = |si: usize| {
            let sp = scene.sprites.get(si);
            sp.is_some_and(|sp| !sp.hidden && !sp.motion.as_deref().is_some_and(|m| m.climb.inside))
        };
        let pc_eyes: Vec<([f32; 3], f32)> = w
            .pcs
            .iter()
            .filter_map(|&pi| {
                let pc = w.entities.get(pi).filter(|pc| pc.present() && !pc.dead && !pc.ko)?;
                let si = pc.sprite.filter(|&si| in_sight(si))?;
                // `FUN_004a0a30`: 1.95 in lookout posture 0x10 [bin].
                let mult = if pc.posture == 0x10 { 1.95 } else { 1.5 };
                Some((scene.ai.eye_point(scene, si), mult * difficulty))
            })
            .collect();
        for (ei, e) in w.entities.iter_mut().enumerate() {
            if !due(ei, e) {
                continue;
            }
            if e.kind == EntityKind::Soldier && e.ally {
                e.blipped = false;
                continue;
            }
            let Some(si) = e.sprite.filter(|&si| in_sight(si)) else { continue };
            // `FUN_00488b80` case 0: an allied soldier who sees him reveals him as well [bin].
            if e.kind == EntityKind::Soldier && scene.ai.ally_sees(scene, si) {
                e.blipped = false;
                continue;
            }
            let target = scene.ai.eye_point(scene, si);
            let seen = pc_eyes.iter().any(|&(eye, mult)| {
                let dx = target[0] - eye[0];
                let dy = (target[1] - eye[1]) * Y_STRETCH;
                let dz = target[2] - eye[2];
                let in_range = if dz >= 0.0 {
                    let r = base_range * mult;
                    dx * dx + dy * dy + dz * dz < r * r
                } else {
                    let r = (base_range - dz) * mult;
                    dx * dx + dy * dy < r * r
                };
                let patch_on = |k| scene.world.patches.is_obstacle_enabled(k);
                in_range && line_of_sight(&scene.ai.prisms, patch_on, &cart_prisms, eye, target)
            });
            e.blipped = !seen;
        }
    }

    /// Positions and world objects the scene owns; finished delegated moves arrive here.
    fn sync_from_scene(&mut self, scene: &Scene) {
        let mut msgs = Vec::new();
        let building_of = |a: Option<usize>| scene.nav.as_ref().and_then(|n| n.areas.get(a?)?.building);
        for e in self.host.world.entities.iter_mut() {
            e.area_building = None;
            let Some(sp) = e.sprite.and_then(|s| scene.sprites.get(s)) else { continue };
            if let Some(m) = sp.motion.as_deref() {
                e.area_building = building_of(m.area);
                let delegated = e.moving.is_some_and(|m| m.delegated);
                if delegated || m.is_moving() || !e.scripted {
                    (e.pos, e.dir, e.layer) = (m.pos, m.dir, m.layer);
                }
                if delegated && !m.is_moving() {
                    arrive(e, &mut msgs);
                }
            } else if !e.scripted && let Some(w) = sp.walk_state(self.tick) {
                (e.pos, e.dir) = ((w.pos.0 as f32, w.pos.1 as f32), w.dir);
            }
        }
        self.host.messages.extend(msgs);
        let w = &mut self.host.world;
        for (i, p) in w.patches.iter_mut().enumerate() {
            if i < scene.world.patches.patches.len() {
                p.active = scene.is_patch_active(i);
            }
        }
        for (i, g) in w.gates.iter_mut().enumerate() {
            if i < scene.world.patches.door_enabled.len() {
                g.activation = scene.is_gate_open(i);
            }
            if let Some(&flags) = scene.world.patches.door_flags.get(i) {
                g.flags = flags;
            }
        }
        for e in w.entities.iter_mut().filter(|e| e.kind == EntityKind::Cart) {
            if let Some(c) = scene.world.carts.carts.get(e.slot) {
                (e.pos, e.dir) = (c.pos, c.facing);
            }
        }
    }

    /// The player gave hero `sprite` a direct order, which the sequences may not undo.
    pub fn player_ordered(&mut self, sprite: usize) {
        let Some(e) = self.host.world.entity_of_sprite(sprite) else { return };
        if let Some(sp) = self.host.spars.remove(&e) {
            end_spar_opponent(&mut self.host, sp.opponent);
        }
        self.interrupt(e);
    }

    /// The script walks hero `sprite` and lets no order in before he is there.
    pub fn walk_protected(&self, sprite: usize) -> bool {
        let e = self.host.world.entity_of_sprite(sprite);
        e.is_some_and(|e| self.host.world.entities[e].moving.is_some_and(|m| m.protected))
    }

    /// Entity `e` stops what the sequences had it doing ([`Player::cancel`]).
    fn interrupt(&mut self, e: usize) {
        self.player.cancel(e);
        let en = &mut self.host.world.entities[e];
        (en.moving, en.turn_to, en.anim, en.scripted) = (None, None, None, false);
    }

    /// Scripted moves of heroes go through the scene's pathfinding (`Scene::order_move`).
    fn delegate_moves(&mut self, scene: &mut Scene) {
        for e in &mut self.host.world.entities {
            let Some(m) = e.moving.filter(|m| !m.delegated && !m.direct) else { continue };
            let Some(si) = e.sprite.filter(|&s| scene.sprites.get(s).is_some_and(|sp| sp.motion.is_some())) else {
                continue;
            };
            if let Some(mv) = scene.sprites[si].motion.as_deref_mut() {
                // The mover starts from where the script world has the hero.
                if mv.feet() != e.ipos() {
                    (mv.pos, mv.area) = (e.pos, None);
                }
            }
            let run = m.speed > WALK_SPEED;
            let inside = (m.arrival == Arrival::EnterBuilding).then(|| scene.door_inside_near(m.target)).flatten();
            if inside.is_some_and(|(area, at)| scene.order_move_into(&[si], area, at, run) > 0)
                || scene.order_move(&[si], m.target, run) > 0
            {
                e.moving = Some(Movement { delegated: true, ..m });
            } else if self.host.messages.is_empty() && scene.no_way_to(si, m.target) {
                // A walk without a way is not even recorded (`0x582640` → 0): H02's Marian, still in the castle, does
                // not come on foot to where a message of the next step puts her (`SetActorLocation`, still queued here) [bin].
                e.moving = None;
            }
        }
    }

    fn auto_close_popup(&mut self) {
        match (self.host.popups.front(), self.popup_shown) {
            (Some(p), Some((shown, at))) if p.0 == shown => {
                if self.popup_auto_close.is_some_and(|d| self.tick >= at + d) {
                    self.close_popup();
                }
            }
            (front, _) => self.popup_shown = front.map(|p| (p.0, self.tick)),
        }
    }

    /// Close the popup on screen.
    pub fn close_popup(&mut self) -> Option<i32> {
        self.popup_shown = None;
        self.host.popups.pop_front().map(|p| p.1)
    }

    /// Text id of the popup on screen.
    pub fn popup(&self) -> Option<i32> {
        self.host.popups.front().map(|p| p.1)
    }

    pub fn take_ui_events(&mut self) -> Vec<UiEvent> {
        take(&mut self.host.ui_events)
    }

    /// Where scripts put the camera (map pixels), if they did.
    pub fn camera_focus(&self) -> Option<(f32, f32)> {
        self.host.camera.pos
    }

    /// No scroll or lock of a script holds the camera.
    pub fn camera_idle(&self) -> bool {
        self.host.camera.moving.is_none() && self.host.camera.lock.is_none()
    }

    pub fn outcome(&self) -> Option<Outcome> {
        self.host.outcome
    }

    /// Characters the script only placed, turned or played a one-shot animation on, without `LockAI`, go back to
    /// their AI (or the player) once [`Self::apply`] has pushed that state into the sprite **[eng]**: Game.exe has
    /// no separate "scripted" hold. Loop / freeze animations and running moves keep it.
    fn release_idle_npcs(&mut self, scene: &Scene) {
        for e in &mut self.host.world.entities {
            if !e.kind.is_character() || !e.scripted || e.ai_locked || e.moving.is_some() || e.turn_to.is_some() {
                continue;
            }
            let idle = e.anim.is_none_or(|a| {
                a.mode == AnimMode::Once && anim_ticks(e, scene, a.id).is_some_and(|len| self.tick >= a.start + len)
            });
            if idle {
                e.release_to_ai();
                e.scripted = false;
            }
        }
    }

    /// Plays the sparring bouts ([`super::host::Spar`]): PC low strike 59 / 60, its duck 61 / 62, trainer strike 67..75, the
    /// idle fighter waiting in the sword stance **[bin: turn order `FUN_0047dc00`; eng: timing]**.
    fn step_spars(&mut self, scene: &Scene) {
        let tick = self.tick;
        let host = &mut self.host;
        for (pc, mut sp) in host.spars.clone() {
            let fit = |e: usize| {
                let en = host.world.entities.get(e);
                en.is_some_and(|en| en.present() && !en.dead && !en.ko && en.moving.is_none())
            };
            if !fit(pc) || !fit(sp.opponent) {
                host.spars.remove(&pc);
                end_spar_opponent(host, sp.opponent);
                continue;
            }
            if tick < sp.until {
                continue;
            }
            let len = |host: &EngineHost, e: usize, id: u16| anim_ticks(&host.world.entities[e], scene, id).unwrap_or(0);
            for (a, b) in [(pc, sp.opponent), (sp.opponent, pc)] {
                let to = host.world.entities[b].pos;
                host.world.entities[a].face(to);
            }
            let (actor, idle, id) = match sp.phase {
                0 => {
                    sp.strike = if host.random(2) == 0 { 59 } else { 60 };
                    (pc, sp.opponent, Some(sp.strike))
                }
                1 => (pc, sp.opponent, Some(sp.strike + 2)),
                _ => {
                    let usable: Vec<u16> = (67..=75).filter(|&id| len(host, sp.opponent, id) > 0).collect();
                    let pick = (!usable.is_empty()).then(|| usable[host.random(usable.len() as i32) as usize]);
                    (sp.opponent, pc, pick)
                }
            };
            sp.phase = (sp.phase + 1) % 3;
            let n = id.map_or(0, |id| len(host, actor, id));
            for (e, play) in [(actor, id.filter(|_| n > 0)), (idle, None)] {
                let stance = (len(host, e, SPAR_STANCE) > 0).then_some((SPAR_STANCE, AnimMode::Loop));
                let en = &mut host.world.entities[e];
                en.scripted = true;
                let play = play.map(|id| (id, AnimMode::Once)).or(stance);
                en.anim = play.map(|(id, mode)| AnimState { id, start: tick, mode });
            }
            sp.until = tick + n.max(TURN_PAUSE_TICKS);
            host.spars.insert(pc, sp);
        }
    }

    /// Push entity state (visibility, scripted position/facing/animation) into the scene.
    pub fn apply(&self, scene: &mut Scene) {
        let host = &self.host;
        for e in &host.world.entities {
            match e.kind {
                EntityKind::Cart => {
                    scene.set_cart_active(e.slot, e.active && !e.removed);
                    if let Some(cart) = scene.world.carts.carts.get(e.slot) {
                        let hidden = e.removed || cart.off_map();
                        for part in &cart.parts {
                            scene.sprites[part.sprite].hidden = hidden;
                        }
                    }
                }
                EntityKind::Target => {
                    let targets = &mut scene.world.targets;
                    targets.set_active(e.slot, e.present());
                    // Keeps the toggle of #247 across save/load.
                    let flags = targets.targets.get(e.slot).map_or(0, |t| t.flags);
                    if e.take_target
                        && flags & crate::world::TARGET_FLAG_TAKE == 0
                        && flags & crate::world::TARGET_FLAG_SEARCH != 0
                    {
                        targets.toggle_take_target(e.slot);
                    }
                }
                _ => {}
            }
        }
        for (ei, e) in host.world.entities.iter().enumerate() {
            let Some(si) = e.sprite.filter(|&s| s < scene.sprites.len()) else { continue };
            if e.kind == EntityKind::Patch {
                // `world::PatchSystem` draws present patches; scripts only hide them.
                scene.sprites[si].hidden |= !e.present();
                continue;
            }
            let carried = host.carried_corpses.values().any(|&c| c == ei);
            let picked = host.picked_up_bonuses.contains(&ei);
            // `SetInvisible` (#180, `BYTE [actor+0x23e]`) only hides from the AI (`0x489021`): H07_Not_MK. Inside a
            // building (bit 13, `FUN_00489680`) a character is not drawn.
            let inside = scene.sprites[si].motion.as_deref().is_some_and(|m| m.climb.inside);
            let absent = !e.present() || carried || picked;
            scene.sprites[si].hidden = absent || inside || scene.ai.has_left_map(si);
            if absent {
                scene.script_absent.insert(si);
            } else {
                scene.script_absent.remove(&si);
            }
            scene.set_blipped(si, e.blipped);
            let sp = &mut scene.sprites[si];
            if !e.scripted || e.moving.is_some_and(|m| m.delegated) {
                continue;
            }
            sp.walk = None;
            if let Some(mv) = sp.motion.as_deref_mut()
                && !mv.is_moving()
            {
                if mv.feet() != e.ipos() {
                    (mv.pos, mv.area) = (e.pos, None);
                }
                mv.dir = e.dir;
            }
            let (x, y) = e.ipos();
            let obj = &sp.rhs.objects[sp.object];
            let table = obj.anim_table();
            let (mut id, mut start, mut hold) = (sp.anim, sp.anim_start, false);
            let standing = || crate::scene::initial_anim(obj, anim::ids::STAND as u32);
            if let Some(a) = e.anim {
                (id, start, hold) = (a.id, a.start, a.mode == AnimMode::Freeze);
                let len = table.group(obj, a.id, e.dir).map_or(0, |g| anim::group_ticks(&obj.groups[g]));
                if a.mode == AnimMode::Once && self.tick >= a.start + len {
                    (id, start) = (standing().unwrap_or(a.id), a.start + len);
                }
            } else if e.moving.is_none() && !table.has(id) {
                id = standing().unwrap_or(id);
            }
            id = host.anim_replacements.get(&(ei, id)).copied().unwrap_or(id);
            if let Some(g) = table.group(obj, id, e.dir) {
                sp.anim = id;
                sp.group = g;
            }
            sp.anim_start = start;
            sp.anim_hold = hold;
            sp.pos = (x, y);
            if matches!(sp.kind, crate::scene::SpriteKind::Hero | crate::scene::SpriteKind::Actor) {
                sp.origin = (x - obj.anchor.0 as i32, y - obj.anchor.1 as i32);
                sp.sort_y = y;
            }
        }
        // Restores a re-activated patch.
        for (i, p) in host.world.patches.iter().enumerate() {
            if p.entity.is_some_and(|e| host.world.entities[e].present()) {
                scene.set_patch_anim_active(i, p.anim_active);
            }
        }
    }
}

part!(ScriptRuntime {
    tick, popup_auto_close, handler_calls, occupancy, popup_shown, started, actions, finalized,
    zone_pos since 55 = Vec::new(), zone_indoors since 70 = Vec::new(),
});

/// Sword-stance order / animation (54) of a fighter waiting for his turn (`FUN_0047dc00`) [bin].
pub(crate) const SPAR_STANCE: u16 = 54;
/// Shortest step of a sparring exchange when an animation is missing **[eng]**.
const TURN_PAUSE_TICKS: u64 = 8;

/// Unless another PC still spars with him, the trainer leaves his stance for his AI (`release_idle_npcs`).
pub(crate) fn end_spar_opponent(host: &mut EngineHost, opponent: usize) {
    if host.spars.values().all(|s| s.opponent != opponent)
        && let Some(en) = host.world.entities.get_mut(opponent)
    {
        en.anim = None;
    }
}
