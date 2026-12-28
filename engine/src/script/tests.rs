//! Script runtime tests against the real game data (skipped when it is missing).

use super::host::{Message, Outcome, SoundEvent, UiEvent, WorldOp};
use super::runtime::{ScriptRuntime, step_scene};
use super::world::{Entity, EntityKind, LocationKind, handle, tag, unhandle};
use crate::actions::{Heard, HeardKind, Hit, Noise, NpcState, Order, noise_type};
use crate::ai::{AiEvent, Npc, Role, main_state, sub};
use crate::anim::ids::STAND;
use crate::gamedata::{GameData, test_game_data};
use crate::nav::{Caps, LinkKind};
use crate::scene::Scene;
use crate::world::{TargetEvent, TargetInteractKind};
use rhvm::{NativeHost, RecordedAction, Sequence, SequenceStep};
use std::collections::BTreeSet;

type Point = (f32, f32);

fn missions(gd: &GameData) -> Vec<String> {
    let dir = gd.require(&["DATA", "Levels"]).unwrap();
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".scb").map(str::to_string))
        .collect();
    v.sort();
    v
}

fn actor(i: usize) -> i32 {
    handle(tag::ACTOR, i) as i32
}

fn dist(a: Point, b: Point) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn centroid(poly: impl Iterator<Item = Point> + ExactSizeIterator) -> Point {
    let n = poly.len() as f32;
    poly.fold((0.0, 0.0), |a, p| (a.0 + p.0 / n, a.1 + p.1 / n))
}

/// A mission running with its script; hint popups close by themselves.
struct Run {
    scene: Scene,
    rt: ScriptRuntime,
}

fn mission(name: &str) -> Option<Run> {
    Some(Run::load(&test_game_data()?, name))
}

/// `name` after `StartUp.Initialize` and `ticks` ticks.
fn running(name: &str, ticks: u64) -> Option<Run> {
    let mut m = mission(name)?;
    m.rt.start(&m.scene);
    m.rt.apply(&mut m.scene);
    m.run(ticks);
    Some(m)
}

impl Run {
    fn load(gd: &GameData, name: &str) -> Run {
        let scene = Scene::load(gd, name).unwrap();
        let mut rt = ScriptRuntime::load(gd, &scene).unwrap().expect("mission has a script");
        rt.popup_auto_close = Some(5);
        Run { scene, rt }
    }

    fn tick(&mut self) {
        let t = self.rt.tick + 1;
        step_scene(&mut self.scene, Some(&mut self.rt), t);
        self.rt.tick(&mut self.scene);
        self.rt.apply(&mut self.scene);
    }

    fn run(&mut self, ticks: u64) {
        self.run_until(ticks, |_| false);
    }

    /// Ticks until `done`; returns whether it was within `max` ticks.
    fn run_until(&mut self, max: u64, mut done: impl FnMut(&mut Run) -> bool) -> bool {
        let found = (0..max).any(|_| {
            self.tick();
            done(self)
        });
        assert!(self.rt.errors.is_empty(), "{}: {:?}", self.scene.mission_name, self.rt.errors);
        found
    }

    fn call(&mut self, native: u16, args: &[i32]) -> i32 {
        self.rt.host.call_native_for_test(native, args)
    }

    fn entity(&self, i: usize) -> &Entity {
        &self.rt.host.world.entities[i]
    }

    fn entity_mut(&mut self, i: usize) -> &mut Entity {
        &mut self.rt.host.world.entities[i]
    }

    fn sprite(&self, i: usize) -> usize {
        self.entity(i).sprite.expect("a sprite")
    }

    fn named(&self, prefix: &str) -> usize {
        let named = |e: &Entity| e.name.as_deref().is_some_and(|n| n.starts_with(prefix));
        self.rt.host.world.entities.iter().position(named).expect(prefix)
    }

    fn robin(&self) -> usize {
        self.scene.heroes().into_iter().find(|&h| self.scene.sprites[h].label.starts_with("RobinHood")).unwrap()
    }

    fn target(&self, prefix: &str) -> usize {
        let targets = &self.scene.world.targets.targets;
        targets.iter().position(|t| t.script.as_deref().is_some_and(|n| n.starts_with(prefix))).expect(prefix)
    }

    fn arrow_hits(&mut self, slot: usize) {
        let targets = &mut self.scene.world.targets;
        assert!(targets.is_shootable(slot));
        let sprite = targets.targets[slot].sprite.unwrap();
        let robin = self.rt.host.world.entities[self.rt.host.world.pcs[0]].sprite.unwrap();
        assert!(targets.on_arrow_hit_sprite(sprite, robin));
    }

    fn npc(&self, sprite: usize) -> &Npc {
        &self.scene.ai.npcs[self.scene.ai.npc_of(sprite).unwrap()]
    }

    /// A point of the script location `prefix`, and its layer.
    fn zone(&self, prefix: &str) -> (Point, u16) {
        let mut locations = self.rt.host.world.locations.iter();
        let l = locations.find(|l| l.name().is_some_and(|n| n.starts_with(prefix))).expect(prefix);
        let LocationKind::Sector { poly, .. } = &l.kind else { panic!("{prefix}: not a sector") };
        let c = centroid(poly.iter().map(|p| (p.0 as f32, p.1 as f32)));
        let toward = |p: &(i16, i16), k: i16| {
            (c.0 + (p.0 as f32 - c.0) * f32::from(k) / 10.0, c.1 + (p.1 as f32 - c.1) * f32::from(k) / 10.0)
        };
        let mut points = std::iter::once(c).chain(poly.iter().flat_map(|p| (1..10).map(move |k| toward(p, k))));
        (points.find(|&p| l.contains(p)).expect(prefix), l.layer)
    }

    fn place_in(&mut self, s: usize, pos: Point, area: Option<usize>, layer: u16) {
        let sp = &mut self.scene.sprites[s];
        let anchor = sp.object().anchor;
        let m = sp.motion.as_deref_mut().unwrap();
        (m.pos, m.area, m.layer, m.next) = (pos, area, layer, 0);
        m.path.clear();
        sp.pos = m.feet();
        sp.origin = (sp.pos.0 - anchor.0 as i32, sp.pos.1 - anchor.1 as i32);
    }

    fn place(&mut self, s: usize, pos: Point, layer: u16) {
        let nav = self.scene.nav.as_ref().unwrap();
        let area = nav.locate(pos, Some(layer));
        self.place_in(s, pos, area, area.map_or(layer, |a| nav.areas[a].layer));
    }

    fn place_near(&mut self, s: usize, other: usize, (dx, dy): Point) {
        let m = self.scene.sprites[other].motion.as_deref().unwrap();
        let (pos, area, layer) = ((m.pos.0 + dx, m.pos.1 + dy), m.area, m.layer);
        self.place_in(s, pos, area, layer);
    }

    /// `(dx, dy)` of a point `d` px from `s` in its view direction + `turn` / 16.
    fn offset(&self, s: usize, turn: u8, d: f32) -> Point {
        let dir = self.scene.sprites[s].motion.as_deref().unwrap().dir;
        crate::actions::items::dir_offset((dir + turn) & 15, d)
    }

    fn moving(&self, s: usize) -> bool {
        self.scene.sprites[s].motion.as_deref().unwrap().is_moving()
    }

    fn inside(&self, s: usize) -> bool {
        self.scene.sprites[s].motion.as_deref().unwrap().climb.inside
    }

    fn house_doors(&self, s: usize) -> Vec<usize> {
        let nav = self.scene.nav.as_ref().unwrap();
        let m = self.scene.sprites[s].motion.as_deref().unwrap();
        let mut doors: Vec<usize> = (0..nav.links.len())
            .filter(|&li| nav.links[li].kind == LinkKind::BuildingDoor && nav.is_door_open_for_pc(li))
            .filter(|&li| {
                let b = nav.links[li].b;
                nav.find_path_caps(m.area.unwrap(), m.pos, b.area, b.pos, Caps::NPC).is_some()
            })
            .collect();
        let d = |li: usize| dist(nav.links[li].a.pos, m.pos);
        doors.sort_by(|&x, &y| d(x).total_cmp(&d(y)));
        doors
    }

    fn door_frame(&self, d: usize) -> Point {
        let door = self.scene.level.buildings.iter().flat_map(|b| &b.doors).nth(d).unwrap();
        centroid(door.poly.iter().map(|p| (p.0 as f32, p.1 as f32)))
    }

    fn knock_out(&mut self, sprite: usize) {
        self.scene.on_npc_hit(sprite, None, Hit { health: 0, ko: 300 });
    }

    fn whistle(&mut self, sprite: usize) {
        let p = self.scene.feet_of(sprite);
        let z = self.scene.ai.point3(&self.scene, sprite)[2];
        let source = self.scene.heroes()[0];
        let (kind, pos) = (HeardKind::Whistle, (p.0 + 60.0, p.1));
        self.scene.actions.stimuli.heard.push(Heard { kind, pos, z, radius: 400.0, source, to: None });
    }

    fn sequence(&mut self, actions: Vec<RecordedAction>) {
        let steps = (0..).zip(actions).map(|(level, action)| SequenceStep { level, action }).collect();
        self.rt.host.new_sequences.push(Sequence { steps });
    }

    fn has_diagnostic(&self, text: &str) -> bool {
        self.rt.host.diagnostics.iter().any(|d| d.contains(text))
    }

    /// Variable `i` of the StartUp class.
    fn startup_var(&self, i: usize) -> u32 {
        self.rt.vm.instances[self.rt.vm.startup_index().unwrap()].h_vars[i]
    }
}

#[test]
fn h01_intro_sequence() {
    let Some(mut m) = mission("H01_Lin_VL") else { return };
    m.rt.popup_auto_close = None;
    m.rt.start(&m.scene);
    // StartUp.Initialize deactivates actors 19..32 (FLIM elements) and 99 (a BOOM target).
    for i in (19..=32).chain([99]) {
        assert!(!m.entity(i).active, "actor {i}");
    }
    assert_eq!(m.entity(99).kind, EntityKind::Target);
    assert_eq!(m.entity(126).kind, EntityKind::Hero);
    assert_eq!(m.rt.player.running.len(), 1);

    let mut popups = Vec::new();
    for _ in 0..200 {
        m.rt.tick(&mut m.scene);
        popups.extend(m.rt.take_ui_events().into_iter().filter_map(|ev| match ev {
            UiEvent::Popup { text } => Some(text),
            _ => None,
        }));
        // Popups block the sequence until closed.
        assert!(m.rt.host.popups.len() <= 1);
        if m.rt.popup().is_some() && m.rt.tick % 10 == 0 {
            assert_eq!(m.rt.camera_focus(), None, "camera jumps only after the third popup");
            m.rt.close_popup();
        }
    }
    assert_eq!(popups, [0, 1, 2]);
    assert_eq!(m.rt.host.camera.jumps, 1);
    assert_eq!(m.rt.camera_focus(), Some(m.entity(126).pos));
    assert!(m.rt.player.running.is_empty());
    assert_eq!(m.rt.host.objectives.first().map(|o| (o.text, o.primary)), Some((0, true)));
    assert!(m.rt.errors.is_empty(), "{:?}", m.rt.errors);

    m.rt.apply(&mut m.scene);
    let off: Vec<_> = m.rt.host.world.entities.iter().filter(|e| !e.active).filter_map(|e| e.sprite).collect();
    assert!(!off.is_empty() && off.iter().all(|&s| m.scene.sprites[s].hidden));
    let drawn = m.scene.sprites.iter().filter(|s| !s.hidden && s.placement_at(0).is_some()).count();
    assert_eq!(m.scene.placements(0).count(), drawn);
}

/// Every mission for 3 minutes with every system on: no VM errors, typed handles of the right
/// kind; every script class is bound to an actor, a script sector or a RAIL waypoint.
#[test]
fn all_missions_full_systems() {
    let gd = game_data!();
    let names = missions(&gd);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(1, usize::from).min(8).min(names.len().max(1));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(name) = names.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let mut m = Run::load(&gd, name);
                    let world = &m.rt.host.world;
                    for (ci, class) in m.rt.vm.script.classes.iter().enumerate() {
                        let bound = Some(ci) == m.rt.vm.startup_index()
                            || world.entity_by_name(&class.name).is_some()
                            || world.locations.iter().any(|l| l.name() == Some(&class.name))
                            || m.rt.waypoints.values().any(|&c| c == ci);
                        assert!(bound, "{name}: {}", class.name);
                    }
                    m.rt.popup_auto_close = Some(50);
                    m.run_until(25 * 180, |m| m.rt.outcome().is_some());
                    // Script mistakes of the shipped files: #229 on BOOM targets (Tac03/Tac21), #128 on patches (Emb09's
                    // `ejectage` loops over every actor; `0x575f00` logs it and returns 0).
                    let mut bad = m.rt.host.kind_mismatches.clone();
                    bad.retain(|b| b.0 != 229 && !(b.0 == 128 && b.2 == "Patch"));
                    assert!(bad.is_empty(), "{name}: {bad:?}");
                }
            });
        }
    });
}

#[test]
fn scrolls_run_is_taken() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let gd = game_data!();
    let names = missions(&gd);
    let next = AtomicUsize::new(0);
    let taken = AtomicUsize::new(0);
    let calls = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(1, usize::from).min(6).min(names.len().max(1));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(name) = names.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let mut m = Run::load(&gd, name);
                    m.rt.start(&m.scene);
                    let Some(hero) = m.scene.heroes().first().copied() else { continue };
                    let (mut local_taken, mut local_calls) = (0usize, 0usize);
                    for k in 0..m.scene.world.scrolls.scrolls.len() {
                        let before = m.rt.handler_calls;
                        m.scene.world.scrolls.collect_now(hero, k, &mut m.scene.sprites);
                        m.rt.tick(&mut m.scene);
                        local_calls += usize::from(m.rt.handler_calls > before);
                        let s = &m.scene.world.scrolls.scrolls[k];
                        if s.collected {
                            assert!(s.sprite.is_some_and(|i| m.scene.sprites[i].hidden), "{name}: a taken scroll stays drawn");
                            local_taken += 1;
                        }
                        m.run(30);
                    }
                    taken.fetch_add(local_taken, Ordering::Relaxed);
                    calls.fetch_add(local_calls, Ordering::Relaxed);
                }
            });
        }
    });
    let (calls, taken) = (calls.into_inner(), taken.into_inner());
    assert!(calls > 200 && taken > 100, "{calls} {taken}");
}

/// `ActivatePatch` (#145, `0x550150`) / `DeactivatePatch` (#146, `0x550220`): all patches start inactive; one-shot
/// patches ignore a repeated activation, repeatable ones toggle off; neither plays a sound (`0x94`/`0x95` are
/// anim ids).
#[test]
fn patch_natives_follow_game_semantics() {
    for (name, repeatable) in [("H03_Der_MK", 6usize), ("H01_Lin_VL", 9)] {
        let Some(mut m) = mission(name) else { return };
        let world = &m.rt.host.world;
        assert!(world.patches.iter().all(|p| !p.active), "{name}: a patch starts active");
        let rep: Vec<usize> = (0..world.patches.len()).filter(|&i| world.patch_repeatable[i]).collect();
        assert_eq!(rep, [repeatable], "{name}");
        let one = usize::from(repeatable == 0);
        for (native, p, active) in [
            (145, one, true),
            (145, one, true),
            (146, one, false),
            (145, one, true),
            (145, repeatable, true),
            (145, repeatable, false),
            (145, repeatable, true),
            (146, repeatable, false),
            (146, repeatable, false),
        ] {
            m.call(native, &[handle(tag::PATCH, p) as i32]);
            let op = m.rt.host.world_ops.pop();
            assert!(matches!(op, Some(WorldOp::Patch { patch, .. }) if patch == p), "{op:?}");
            assert_eq!(m.rt.host.world.patches[p].active, active, "{name}: #{native} on {p}");
        }
        assert!(m.rt.host.sound_events.is_empty());
        m.call(145, &[handle(tag::PATCH, one) as i32]);
        m.rt.tick(&mut m.scene);
        assert!(m.scene.is_patch_active(one));
    }
}

#[test]
fn repulsive_points_recorded_and_removed() {
    let Some(mut m) = running("Emb01_FoA_EC", 1) else { return };
    let n = m.rt.host.repulsive_points.len();
    assert!(n >= 3, "created by StartUp.Initialize");
    let id = *m.rt.host.repulsive_points.keys().next().unwrap();
    m.call(227, &[handle(tag::REPULSOR, id) as i32]);
    assert_eq!(m.rt.host.repulsive_points.len(), n - 1);
    assert!(!m.rt.host.repulsive_points.contains_key(&id));
}

#[test]
fn bonus_pickup_completes_emb01_objective() {
    let Some(mut m) = running("Emb01_FoA_EC", 50) else { return };
    assert!(!m.rt.host.objectives[0].done);
    let hero = m.scene.heroes()[0];
    for (bonus, id) in (73..=75).enumerate() {
        assert_eq!(m.call(235, &[actor(id)]), 0, "bonus {id} starts unpicked");
        m.scene.world.bonuses.collect_now(hero, bonus, &mut m.scene.sprites).expect("collected");
    }
    m.run(30);
    for id in 73..=75 {
        assert_eq!(m.call(235, &[actor(id)]), 1, "bonus {id} is picked up");
    }
    assert!(m.rt.host.objectives[0].done, "Hourglass completes objective 0");
}

#[test]
fn play_jingle_6_emits_sound_event() {
    let Some(mut m) = mission("H01_Lin_VL") else { return };
    m.rt.host.call(251, &[]).unwrap();
    assert_eq!(m.rt.take_sound_events(), [SoundEvent::Jingle(6)]);
}

#[test]
fn pc_actions_and_skills_reflect_profile_stats() {
    let Some(mut m) = running("S04_Der_EC", 1) else { return };
    let pc = m.rt.host.world.pcs[0];
    assert!(m.rt.host.pc_tables.contains_key(&pc));
    let action = (0..30).find(|&a| m.rt.host.pc_has_action(pc, a)).expect("an action from profile.cpf");
    assert_eq!(m.call(209, &[actor(pc), action]), 1);
    assert_eq!(m.call(210, &[action]), 1);
    // #115 SetActionAvailable switches a HUD slot; #209 / #210 read only the profile tables (`0x57a2b0`).
    assert_eq!(m.call(115, &[actor(pc), 0, 0]), 1);
    assert_eq!(m.call(115, &[actor(pc), 6, 0]), 0);
    assert_eq!(m.call(209, &[actor(pc), action]), 1);
    let missing = (0..30).find(|&a| !m.rt.host.pc_has_action(pc, a)).expect("an action the PC lacks");
    assert_eq!(m.call(209, &[actor(pc), missing]), 0);
    // H02's StartUp tests #253 for Tuck and Stuteley: no defeat at once.
    let m = running("H02_Not_EC", 50).unwrap();
    assert!(m.rt.host.outcome.is_none());
}

#[test]
fn pc_selection_and_action_state_sync() {
    let Some(mut m) = running("S05_Yrk_EC", 1) else { return };
    let pcs = m.rt.host.world.pcs.clone();
    let (pc0, pc1) = (pcs[0], pcs[1]);
    let mask = m.rt.host.selected_mask;
    let selected = (0..pcs.len().min(32)).filter(|&i| mask & 1 << i != 0 && m.entity(pcs[i]).present()).count();
    assert_eq!(m.call(249, &[]), selected as i32);

    m.rt.host.selected_mask = 1 << 1;
    assert_eq!((m.call(248, &[actor(pc0)]), m.call(248, &[actor(pc1)])), (0, 1));
    assert_eq!(m.call(249, &[]), 1);
    assert_eq!((m.call(250, &[0]), m.call(250, &[1])), (actor(pc1), 0));

    // #258 HasAnyActionSelected.
    assert_eq!(m.call(258, &[actor(pc0)]), 0);
    m.rt.host.armed_mask = 1;
    assert_eq!(m.call(258, &[actor(pc0)]), 1);

    // #259 GetActionState, #100 GetMovementStyle, #101 GetAction.
    let s = m.sprite(pc0);
    m.scene.order_crouch(s, true).expect("hero can crouch");
    m.run(20);
    assert_eq!([259, 100, 101].map(|n| m.call(n, &[actor(pc0)])), [10, 0, 0]);
    m.scene.order_crouch(s, false).expect("hero can stand");
    m.run(20);
    let p = m.entity(pc0).pos;
    let steps = [(40.0, 0.0), (-40.0, 0.0), (0.0, 40.0), (0.0, -40.0)];
    assert!(steps.iter().any(|d| m.scene.order_move(&[s], (p.0 + d.0, p.1 + d.1), true) == 1));
    m.run(1);
    assert_eq!([259, 100].map(|n| m.call(n, &[actor(pc0)])), [3, 1]);
}

#[test]
fn recorded_actions_and_diagnostics() {
    let Some(mut m) = mission("H02_Not_EC") else { return };
    let pc = m.rt.host.world.pcs[0];
    let h = handle(tag::ACTOR, pc);
    let action = |action, arg| RecordedAction::Action { actor: h, action, arg };
    // Facing (#59 action 1) and animation overrides (#60, #61).
    m.sequence(vec![action(1, 5), RecordedAction::ReplaceAnim { actor: h, old_anim_id: 3, new_anim_id: 5 }]);
    m.run(5);
    assert_eq!(m.entity(pc).dir, 5);
    assert_eq!(m.rt.host.anim_replacements.get(&(pc, 3)), Some(&5));
    m.sequence(vec![RecordedAction::RestoreAnim { actor: h, anim_id: 3 }]);
    m.run(5);
    assert!(!m.rt.host.anim_replacements.contains_key(&(pc, 3)));

    // #238 GetDifficulty reads the profile's difficulty (`0x57b150`) and logs nothing.
    let before = m.rt.host.diagnostics.len();
    m.rt.host.difficulty = 2;
    assert_eq!(m.rt.host.call(238, &[]).unwrap(), rhvm::Value(2));
    assert_eq!(m.rt.host.diagnostics.len(), before);

    let ours = |a: &RecordedAction| matches!(a, RecordedAction::Action { actor, .. } if *actor == h);
    m.sequence((0..=20).map(|a| action(a, 0)).collect());
    m.run(1);
    assert!(m.run_until(600, |m| !m.rt.player.running.iter().any(|r| r.seq.steps.iter().any(|s| ours(&s.action)))));
    assert!(!m.has_diagnostic("unmodelled script action"), "{:?}", m.rt.host.diagnostics);
    m.sequence(vec![action(99, 0)]);
    m.run(1);
    assert!(m.has_diagnostic("unmodelled script action 99"));
}

/// An arrow in the hay target `Cible1` of H01 runs `ActivatedByArrow`: hit animation 210.
#[test]
fn h01_hay_target_activated_by_arrow() {
    let Some(mut m) = running("H01_Lin_VL", 80) else { return };
    let slot = m.target("Cible1_");
    m.arrow_hits(slot);
    m.run(15);
    let e = m.rt.host.world.slot_entity(EntityKind::Target, slot).unwrap();
    assert_eq!(m.entity(e).anim.map(|a| a.id), Some(210));
}


/// Croisement01's first patch closes the road with hole 0x2 (`0x5559b0`, `0x555a10`) and kills who stands there
/// (`0x4d2a53..0x4d2a9e`); `DeactivatePatch` opens it again. Nottingham's patch 10 frees holes 0x1 [bin].
#[test]
fn patch_closes_and_opens_walking_holes() {
    let Some(Run { scene: mut s, .. }) = mission("Emb01_FoA_EC") else { return };
    let area = |s: &Scene, flat: usize| s.nav.as_ref().unwrap().flat[flat].unwrap();
    let a = area(&s, 0);
    let hole = |s: &Scene, a: usize, id: u32| s.nav.as_ref().unwrap().areas[a].switch_holes.iter().find(|h| h.0 == id).unwrap().1.clone();
    let mid = |h: &[(f32, f32)]| {
        let n = h.len() as f32;
        h.iter().fold((0.0, 0.0), |c, p| (c.0 + p.0 / n, c.1 + p.1 / n))
    };
    let free = |s: &Scene, a: usize, p| s.nav.as_ref().unwrap().areas[a].contains(p);
    let p = mid(&hole(&s, a, 0x2));
    assert!(free(&s, a, p));
    let h = s.heroes()[0];
    s.relocate(h, p, 0, 0);
    s.activate_patch(0, 1);
    assert!(!free(&s, a, p));
    s.step(2);
    assert!(s.health_of(h).unwrap() <= 0);
    s.set_patch_active(0, false, 3);
    assert!(free(&s, a, p));

    let Some(Run { scene: mut s, .. }) = mission("H07_Not_MK") else { return };
    let a = area(&s, 0);
    let p = mid(&hole(&s, a, 0x1));
    assert!(!free(&s, a, p));
    s.activate_patch(10, 1);
    assert!(free(&s, a, p));
}

/// Whoever passes a door linked to a patch sets the patch off (`door+0xb0`, `0x46d6fa..0x46d708`) [bin].
#[test]
fn passing_the_prison_door_swings_it_open() {
    let Some(Run { scene: mut s, .. }) = mission("H07_Not_MK") else { return };
    let patch = s.world.patches.patch_of_door(58).unwrap();
    assert_eq!(s.world.patches.patches[patch].name, "Nottingham - porte_prison");
    let nav = s.nav.as_ref().unwrap();
    let l = nav.links[nav.door_links[58].unwrap()].clone();
    let h = s.heroes()[0];
    let layer = nav.areas[l.a.area].layer;
    let flat = nav.areas[l.a.area].flat as i16;
    s.relocate(h, l.a.pos, flat, layer);
    assert_eq!(s.order_move_into(&[h], l.b.area, l.b.pos, false), 1);
    let opened = (1..200).any(|t| {
        s.step(t);
        s.world.patches.patches[patch].opening || s.is_patch_active(patch)
    });
    assert!(opened);
    assert_eq!(s.sprites[h].motion.as_deref().unwrap().area, Some(l.b.area));
}

/// Whoever is put elsewhere on his way goes on to its next corner (`0x5b8953`) [bin].
#[test]
fn placed_walker_keeps_the_rest_of_his_way() {
    let Some(Run { scene: mut s, .. }) = mission("Emb04_FoA_MP") else { return };
    let h = s.heroes()[0];
    let flat = s.nav.as_ref().unwrap().flat[0].unwrap();
    s.order_move_into(&[h], flat, (1158.0, 234.0), false);
    let way = |s: &Scene| {
        let m = s.sprites[h].motion.as_deref().unwrap();
        m.path[m.next..].iter().map(|p| p.pos).collect::<Vec<_>>()
    };
    let before = way(&s);
    assert!(before.len() > 1);
    let (from, corner) = (s.feet_of(h), before[0]);
    s.relocate(h, ((from.0 + corner.0) / 2.0, (from.1 + corner.1) / 2.0), 0, 0);
    assert_eq!(way(&s), before);
}

/// Stepping on the ground of the second trap of Croisement01 sets its three patches off (`0x46cd2b..0x46cda4`) [bin].
#[test]
fn stepping_on_the_trap_sets_it_off() {
    let Some(Run { scene: mut s, .. }) = mission("Emb04_FoA_MP") else { return };
    let h = s.heroes()[0];
    let trap = |s: &Scene| {
        let parts = s.world.patches.patches.iter().filter(|p| p.name.contains("piege02"));
        parts.map(|p| p.opening || p.active).collect::<Vec<_>>()
    };
    let nav = s.nav.as_ref().unwrap();
    let path = nav.find_path(nav.flat[0].unwrap(), s.feet_of(h), nav.flat[0].unwrap(), (1158.0, 234.0)).unwrap();
    s.relocate(h, path[path.len() - 2].pos, 0, 0);
    s.step(1);
    assert_eq!(trap(&s), [false; 3]);
    s.order_move_into(&[h], s.nav.as_ref().unwrap().flat[0].unwrap(), (1158.0, 234.0), false);
    assert!((2..60).any(|t| {
        s.step(t);
        trap(&s) == [true; 3]
    }));
}

/// #186 `SetGateFlag8c` locks a door for PCs; #247 `TransformHandleTargetToTakeTarget` toggles `0x0004` / `0x0400`.
#[test]
fn gate_flag_8c_and_transform_take_target_sync_to_world() {
    let Some(mut m) = mission("H07_Not_MK") else { return };
    let silver = m.target("Fleche_d_argent");
    let silver_is = |m: &Run, flags, kind| {
        let t = &m.scene.world.targets;
        assert_eq!((t.targets[silver].flags, t.interact_kind(silver, |_| false, false)), (flags, Some(kind)));
    };
    silver_is(&m, crate::world::TARGET_FLAG_SEARCH, TargetInteractKind::Search);
    // StartUp.Initialize calls #247 on it.
    m.run(1);
    silver_is(&m, crate::world::TARGET_FLAG_TAKE, TargetInteractKind::Take);

    let nav = m.scene.nav.as_ref().unwrap();
    let (gate, link) = (0..m.scene.world.patches.door_enabled.len())
        .filter_map(|d| Some((d, nav.door_links[d]?)))
        .find(|&(_, li)| nav.is_door_open_for_pc(li) && nav.links[li].a.area != nav.links[li].b.area)
        .unwrap();
    for locked in [true, false] {
        m.call(186, &[handle(tag::GATE, gate) as i32, i32::from(locked)]);
        m.run(1);
        assert_eq!(m.scene.nav.as_ref().unwrap().is_door_open_for_pc(link), !locked);
        assert_eq!(m.scene.world.patches.gate_flag(gate, 0), locked);
    }

    let e = m.rt.host.world.slot_entity(EntityKind::Target, silver).unwrap();
    m.call(247, &[actor(e)]);
    m.run(1);
    silver_is(&m, crate::world::TARGET_FLAG_SEARCH, TargetInteractKind::Search);
}

/// A `ZORG` gold bag (kind 9) credits `host.purse` and, through the action effects, `scene.actions.purse`.
#[test]
fn bonus_gold_credits_purse_and_preserves_action_effect_queue() {
    let gd = game_data!();
    let mut found = missions(&gd).into_iter().filter_map(|name| {
        let m = Run::load(&gd, &name);
        let bag = m.scene.world.bonuses.bonuses.iter().find(|b| b.kind == 9).map(|b| (b.index, b.value))?;
        Some((m, bag))
    });
    let (mut m, (bonus, value)) = found.next().expect("a mission with a gold bag");
    let hero = m.scene.heroes()[0];
    let Some(crate::world::BonusEffect::AddMoney(gold)) = crate::world::bonus_effect(9, value) else { panic!() };
    let (script_purse, purse) = (m.rt.host.purse, m.scene.actions.purse);
    assert!(m.scene.world.bonuses.collect_now(hero, bonus, &mut m.scene.sprites).is_some());
    m.rt.tick(&mut m.scene);
    assert_eq!(m.rt.host.purse, script_purse + gold);
    let event = crate::world::BonusEvent::Collected { bonus, hero, kind: 9, value };
    assert_eq!(m.scene.world.bonuses.pending_action_effects(), [event]);
    m.scene.step(0);
    assert_eq!(m.scene.actions.purse, purse + gold);
    assert!(m.scene.world.bonuses.drain_action_effects().is_empty());

    // A dropped coin gives gold but no coffer score.
    let coffer = m.rt.counters.coffer_score;
    assert!(coffer > 0);
    let coin = m.scene.world.bonuses.spawn_coin_drop(m.scene.sprites.len() - 1, m.scene.feet_of(hero), 0, 10);
    assert!(m.scene.world.bonuses.collect_now(hero, coin, &mut m.scene.sprites).is_some());
    m.rt.tick(&mut m.scene);
    assert_eq!(m.rt.host.purse, script_purse + gold + 10);
    assert_eq!(m.rt.counters.coffer_score, coffer);
}

/// #263 `LinkTargetToPatch`.
#[test]
fn linked_patch_opens_with_its_target() {
    let Some(mut m) = running("H01_Lin_VL", 1) else { return };
    let first = |kind| m.rt.host.world.entities.iter().position(|e| e.kind == kind).unwrap();
    let (te, pe) = (first(EntityKind::Target), first(EntityKind::Patch));
    let (target, patch) = (m.entity(te).slot, m.entity(pe).slot);
    m.scene.set_patch_active(patch, false, m.rt.tick);
    m.entity_mut(pe).active = false;
    m.call(263, &[actor(te), actor(pe)]);
    m.scene.world.targets.set_active(target, true);
    m.scene.world.targets.set_flags(target, crate::world::TARGET_FLAG_ARROW);
    let hero = m.scene.heroes()[0];
    assert!(m.scene.world.targets.on_arrow_hit(target, hero));
    m.rt.tick(&mut m.scene);
    assert!(m.scene.is_patch_active(patch) && m.entity(pe).active);
}

/// H02 (Nottingham) round prison tower: StartUp switches off the trigger sectors of gates 83/84
/// (`SetDoorActivation` #191) until a PC steps into `prison02_800003cb`, the street-side doorstep of gate 81, whose
/// `EnterZone` turns 83/84 on and 81/82 off. Route planning ignores the trigger flag (`0x51abe0`).
#[test]
fn h02_prison_tower_interior_reachable() {
    let Some(mut m) = running("H02_Not_EC", 60) else { return };
    let nav = m.scene.nav.as_ref().unwrap();
    let (l81, l83) = (nav.door_links[81].unwrap(), nav.door_links[83].unwrap());
    let (street, floor, floor_pos) = ((400.0, 2300.0), nav.links[l83].b.area, (470.0, 2120.0));
    assert!(nav.areas[floor].contains(floor_pos));
    let path = nav.find_path(nav.locate(street, Some(0)).unwrap(), street, floor, floor_pos).expect("reachable");
    assert!([l81, l83].iter().all(|&l| path.iter().any(|p| p.link == Some(l))), "through gates 81 and 83");
    assert!(nav.links[l81].trigger_active && !nav.links[l83].trigger_active);
    let (c81, c83) = (m.door_frame(81), m.door_frame(83));
    assert_eq!(m.scene.door_at(c81), Some(l81));
    assert_ne!(m.scene.door_at(c83), Some(l83));
    let robin = m.robin();
    assert_eq!(m.scene.order_through_door(&[robin], l83, false), 0);
    m.place(robin, (300.0, 2258.0), 0);
    m.run(4);
    assert_eq!([81, 82, 83, 84].map(|g| m.scene.is_gate_open(g)), [false, false, true, true]);
    assert_eq!(m.scene.door_at(c83), Some(l83));
    assert_ne!(m.scene.door_at(c81), Some(l81));
}

/// H01 (Lincoln) at the start: StartUp's `SetDoorActivation(0)` leaves gates 8, 20, 21, 23, 25 and 37 without a hot
/// trigger sector, and #186 PC-locks gates 20 and 28.
///
/// Gate 22 (tower balcony, kind 3) belongs to `Lincoln - Patch07` (patch 7). Its file flags `+0x8c..` are
/// `[0, 1, 1, 0]`, the alternate set `+0x90..` is all clear; Game.exe only swaps them in the go-active `FUN_00550070`
/// and `DeactivatePatch` `FUN_00550220`, so heroes pass from the start. Entering `ZP07Bas` sends msg 7:
/// `ActivatePatch(7)`, gate 23 hot, gate 22 off.
#[test]
fn h01_gates_at_start_and_balcony_door() {
    let Some(mut m) = running("H01_Lin_VL", 60) else { return };
    for g in [8, 20, 21, 23, 25, 37] {
        assert!(!m.scene.is_gate_open(g), "gate {g}");
    }
    for g in [0, 4, 5, 6, 22, 28] {
        assert!(m.scene.is_gate_open(g), "gate {g}");
    }
    let p = &m.scene.world.patches;
    assert!(p.gate_flag(20, 0) && p.gate_flag(28, 0));
    let nav = m.scene.nav.as_ref().unwrap();
    assert!(!nav.links[nav.door_links[8].unwrap()].trigger_active);
    let l28 = nav.door_links[28].unwrap();
    assert!(!nav.is_door_open_for_pc(l28), "gate 28 padlock");
    for (gate, link) in [(8, None), (20, None), (28, Some(l28))] {
        assert_eq!(m.scene.door_at(m.door_frame(gate)), link, "gate {gate}");
    }
    assert_eq!(m.scene.locked_door_frame_at(m.door_frame(20)), None);

    let p7 = &p.patches[7];
    assert_eq!((p7.name.as_str(), p7.doors.as_slice(), p7.multi_group), ("Lincoln - Patch07", &[22u16][..], false));
    assert!(!m.scene.is_patch_active(7));
    let d22 = m.scene.level.buildings.iter().flat_map(|b| &b.doors).nth(22).unwrap();
    assert_eq!((d22.kind, d22.door_point), (3, (1739, 1009)));
    assert_eq!(p.door_flags[22], [false, true, true, false]);
    let l22 = nav.door_links[22].unwrap();
    assert!(nav.is_door_open_for_pc(l22) && !nav.is_door_lockpickable(l22) && nav.links[l22].trigger_active);
    assert_eq!(m.scene.door_at(m.door_frame(22)), Some(l22));
    assert_eq!(m.scene.locked_door_frame_at(m.door_frame(22)), None);
    let (a, b) = (nav.links[l22].a.area, nav.links[l22].b.area);
    let path = nav.find_path(a, (1727.0, 1013.0), b, (1754.0, 1005.0)).expect("the room behind the balcony");
    assert!(path.iter().any(|p| p.link == Some(l22)));

    let wall = p7.sprite.unwrap();
    assert!(!m.scene.sprites[wall].hidden, "closed facade on load");
    // [obs] The red outline below is a permanent STAT hole on the roof (flat 59).
    let roof = nav.areas.iter().find(|a| a.flat == 59).unwrap();
    assert!(roof.holes.iter().any(|h| h.contains(&(1796., 1176.))));
    assert!(!roof.contains((1771., 1193.)));
    // The balcony end shown in the report is already inside ZP07Bas.
    m.place(m.robin(), (1727., 1013.), 4);
    m.run(4);
    assert!(m.scene.is_patch_active(7));
    assert!(m.scene.sprites[wall].hidden, "script has cut away the facade");
    assert_eq!(m.scene.world.patches.door_flags[22], [false; 4], "alternate flags");
    assert!(m.scene.is_gate_open(23) && !m.scene.is_gate_open(22));
}

/// H01 drawbridge: the rope mechanism (BOOM target slot 4, actor 99, flag `0x0002`) is off until a PC crosses
/// `ZP01TourPtLevis` on the rampart before the tower door (gate 10). Robin then cuts it from the tower room (flat
/// 51 = area 19, where `FUN_004bb3a0` sends him), which activates the bridge patches 4 and 3.
#[test]
fn h01_drawbridge_mechanism_after_tower_zone() {
    let Some(mut m) = running("H01_Lin_VL", 30) else { return };
    let ti = m.entity(99).slot;
    assert_eq!(m.entity(99).name.as_deref(), Some("mecanisme_pont_levis_800001e9"));
    let hot = (1215.0, 1740.0);
    assert!(!m.scene.world.targets.targets[ti].active);
    assert_eq!(m.scene.target_at_tick(hot, 30), None);
    let robin = m.robin();
    m.place(robin, (1361.0, 1717.0), 2);
    m.run(4);
    assert!(m.scene.world.targets.targets[ti].active);
    assert_eq!(m.scene.target_at_tick(hot, 34), Some(ti));
    assert_eq!(m.scene.target_interact_kind(robin, ti), Some(TargetInteractKind::Lever));
    assert!(m.scene.order_interact_target(robin, ti, TargetInteractKind::Lever));
    let room = m.scene.nav.as_ref().unwrap().locate((1250.0, 1760.0), Some(2));
    let (area, at) = m.scene.world.targets.approach[ti].expect("rope walk point");
    assert_eq!(Some(area), room, "the rope's own area");
    assert_eq!(m.scene.sprites[robin].motion.as_ref().unwrap().path.last().map(|p| p.area), room.into());
    m.run(266);
    assert_eq!(m.scene.sprites[robin].motion.as_ref().unwrap().layer, 2);
    assert!(dist(m.scene.feet_of(robin), at) <= crate::world::TARGET_REACH);
    assert!(m.scene.is_patch_active(4) && m.scene.is_patch_active(3));
}

/// Emb08: a merry man who leaves his hiding place on an attack is stopped by the zone's script (`StopActor`), so he
/// turns as told and its sequence goes on to bring the collector (actor 37) and his escort.
#[test]
fn emb08_ambush_starts_when_an_attacker_leaves_his_hiding_place() {
    let Some(mut m) = running("Emb08_FoA_JMS", 410) else { return };
    let (john, guard) = (m.sprite(65), m.sprite(54));
    assert!(m.run_until(60, |m| !m.rt.host.user_locked), "the opening walk ends");
    assert!(!m.entity(37).present() && m.rt.host.globals[3] == 0);
    m.scene.order_action(john, crate::actions::Order::Punch, guard).unwrap();
    assert!(m.run_until(60, |m| m.rt.host.user_locked), "he left the zone");
    m.run(2);
    assert!(!m.scene.actions.heroes[&john].busy(), "his attack is off");
    assert!(m.run_until(200, |m| m.entity(37).present()), "the collector comes");
}

/// Little John kicks the logs from the level's own `stand` point, clear of the crush zone below them. The nearest
/// free ground to the pile lies inside it.
#[test]
fn emb08_log_kick_spares_the_kicker() {
    let Some(mut m) = running("Emb08_FoA_JMS", 410) else { return };
    let logs = m.scene.world.targets.targets.iter().position(|t| t.script.as_deref() == Some("buches_b1_80000050")).unwrap();
    let john = *m.scene.actions.heroes.keys().find(|&&h| m.scene.hero_has_skill(h, 9)).expect("Little John");
    // Past the ambush that leaving the hiding place sets off.
    m.rt.host.globals[3] = 1;
    m.place(john, (440.0, 390.0), 0);
    let kind = m.scene.target_interact_kind(john, logs).unwrap();
    assert!(m.scene.order_interact_target(john, logs, kind));
    m.run(200);
    assert!(m.entity(59).active, "the logs roll");
    assert!(dist(m.scene.feet_of(john), (457.0, 401.0)) <= crate::world::TARGET_REACH);
    assert!(!m.scene.hero_down(john));
}

/// `GetMainPC` (`0x57a8e0`) is Robin wherever he stands in the list, and nobody in a mission without him.
#[test]
fn main_pc_is_robin() {
    for (name, first) in [("S03_FoB_MP", "LittleJohn"), ("H05_Lin_EC", "LittleJohn"), ("H10_Yor_VL", "RobinHood")] {
        let Some(mut m) = running(name, 2) else { return };
        let profile = |m: &Run, e: usize| m.entity(e).profile.clone().unwrap_or_default();
        assert!(profile(&m, m.rt.host.world.pcs[0]).starts_with(first), "{name}");
        let main = unhandle(m.call(211, &[]) as u32, tag::ACTOR).expect("GetMainPC");
        assert!(profile(&m, main).starts_with("RobinHood"), "{name}");
        for e in &mut m.rt.host.world.entities {
            e.profile = e.profile.take().filter(|p| !p.starts_with("Robin"));
        }
        assert_eq!(m.call(211, &[]), 0, "{name}");
    }
}

/// S03: Robin, third in the list, cuts Little John loose. Its script turns anybody but `GetMainPC` away.
#[test]
fn s03_robin_frees_little_john() {
    let Some(mut m) = running("S03_FoB_MP", 2) else { return };
    let (robin, slot) = (m.robin(), m.entity(100).slot);
    m.rt.host.globals[7777] = 1;
    let kind = m.scene.target_interact_kind(robin, slot).unwrap();
    m.place(robin, (1567.0, 322.0), 0);
    assert!(m.scene.order_interact_target(robin, slot, kind));
    assert!(m.run_until(100, |m| m.rt.host.objectives.iter().any(|o| o.text == 0 && o.done)));
}

/// H05: Godwin sends whoever comes without Robin away (popup 6) but keeps his scroll, so Robin can free him later.
#[test]
fn h05_godwin_still_talks_to_robin_after_another_hero() {
    let Some(mut m) = running("H05_Lin_EC", 2) else { return };
    let (godwin, robin) = (m.sprite(52), m.robin());
    let other = m.scene.heroes().into_iter().find(|&h| h != robin).unwrap();
    // The zone of the gaol shows him, its door gives him the scroll.
    m.entity_mut(52).active = true;
    m.run(2);
    m.entity_mut(52).carried_scroll = Some(176);
    m.run(2);
    for (h, free) in [(other, 0), (robin, 1)] {
        m.place_near(h, godwin, (20.0, 0.0));
        m.scene.order_take_npc_scroll(h, godwin).unwrap();
        m.run(5);
        assert_eq!(m.rt.host.globals[0], free);
        assert!(m.entity(52).carried_scroll.is_some());
    }
}

/// `LockAI` (`0x418b80`) ends the walk an NPC is on, like `StopActor`.
#[test]
fn lock_ai_stops_a_walking_npc() {
    let Some(mut m) = running("Tac21_FoB_EC", 2) else { return };
    let rich = m.sprite(40);
    assert!(m.run_until(1500, |m| m.moving(rich)), "he rides along his path");
    let actor = m.call(3, &[40]);
    m.call(134, &[actor, 0]);
    m.run(3);
    let at = m.scene.feet_of(rich);
    m.run(50);
    assert!(!m.moving(rich) && dist(at, m.scene.feet_of(rich)) < 1.0);
}

/// The steps over the threshold of a building cross zone lines like any other; a jump to its door doesn't.
/// S04's `Robin_Libere_Tuck` begins right behind a stair door.
#[test]
fn zone_line_on_a_doorstep_counts() {
    for (outside, enters) in [((1823.0, 931.0), true), ((1900.0, 850.0), false)] {
        let Some(mut m) = running("S04_Der_EC", 2) else { return };
        let robin = m.robin();
        let e = m.rt.host.world.entity_of_sprite(robin).unwrap();
        let set = |m: &mut Run, pos, building| {
            let en = m.entity_mut(e);
            (en.pos, en.layer, en.area_building) = (pos, 6, building);
        };
        set(&mut m, outside, Some(0));
        m.rt.update_zones(true);
        set(&mut m, (1809.0, 945.0), None);
        m.rt.update_zones(true);
        let locations = &m.rt.host.world.locations;
        let is_cell = |l: usize| locations[l].name().is_some_and(|n| n.starts_with("Robin_Libere_Tuck"));
        let cell = m.rt.zones.iter().position(|z| is_cell(z.0)).unwrap();
        assert_eq!(m.rt.occupancy[cell].contains(&e), enters);
    }
}

/// Cutting a `0x0002` (Lever) target plays order 139 (the accept element 0x8b, `0x495b51`) and runs `ActivatedBySword`.
#[test]
fn h04_mechanism_cut_plays_robin_action() {
    let Some(mut m) = running("H04_Lei_VL", 10) else { return };
    let (hero, kind) = (m.robin(), TargetInteractKind::Lever);
    let targets = &m.scene.world.targets.targets;
    let target = (0..targets.len())
        .find(|&t| targets[t].active && m.scene.target_interact_kind(hero, t) == Some(kind))
        .expect("an active Lever mechanism");
    m.scene.world.targets.events.push(TargetEvent::Interact { target, hero, kind });
    m.rt.tick(&mut m.scene);
    m.rt.apply(&mut m.scene);
    m.scene.step(11);
    assert!(m.rt.errors.is_empty(), "{:?}", m.rt.errors);
    assert_eq!(m.scene.actions.heroes[&hero].action(), Some(139));
}

/// `Scene::door_at`: only FARM doors with a frame polygon are hot (`FUN_0051b2a0` gives them a trigger sector).
#[test]
fn door_cursor_only_over_drawn_door_frames() {
    let Some(m) = mission("H02_Not_EC") else { return };
    let links = &m.scene.nav.as_ref().unwrap().door_links;
    assert_eq!(m.scene.door_at(m.door_frame(81)), links[81]);
    let cold = m.scene.level.buildings.iter().flat_map(|b| &b.doors).zip(links).any(|(d, link)| {
        let p = (d.door_point.0 as f32, d.door_point.1 as f32);
        d.poly.is_empty() && link.is_some() && m.scene.door_at(p).is_none()
    });
    assert!(cold, "some connector without a polygon shows no door cursor");
}

/// H01 "ParchArcherDebut": the sequence plays the bark of actor 71 (`RecordSpeak` `FUN_00572ef0`: speak id < 0x78,
/// element 0x92), then hint popups 5 and 22.
#[test]
fn h01_archer_scroll_sequence_speaks_and_hints() {
    let Some(mut m) = running("H01_Lin_VL", 100) else { return };
    let mut scrolls = m.scene.world.scrolls.scrolls.iter();
    let slot = scrolls.position(|s| s.script.as_deref().is_some_and(|n| n.starts_with("ParchArcherDebut"))).unwrap();
    let hero = m.scene.heroes()[0];
    m.scene.world.scrolls.collect_now(hero, slot, &mut m.scene.sprites);
    m.rt.take_ui_events();
    m.run(500);
    let mut events = m.rt.take_ui_events();
    events.drain(..events.iter().position(|e| matches!(e, UiEvent::Speech { .. })).unwrap());
    let popup = |text| UiEvent::Popup { text };
    assert_eq!(events, [UiEvent::Speech { speaker: Some(71), text: 61 }, popup(5), popup(22)]);
}

/// Debut (EmbTut) played through: the wreck `chariot05` lies on the gold bags (actors 73/74). `PostInitialize` sends
/// message 0 to every soldier; each `ProcessMessage(0)` locks him, marches him in and ends with `RecordUnlockAI` +
/// `SetPatrolPath`. An arrow in `cible_merry_men02` sends msgs 3003..3005, which place merry men 37..39. The
/// "Tresor" scroll (msg 2) shows the gold, whose pickup wins.
#[test]
fn embtut_soldiers_patrol_merry_men_join_and_gold_wins() {
    let Some(mut m) = running("EmbTut_FoC_EC", 0) else { return };
    assert_eq!(m.scene.sprites.iter().find(|s| s.label == "chariot05").expect("wreck").origin, (0, 378));
    for id in [73, 74] {
        assert!(m.entity(id).kind == EntityKind::Bonus && !m.entity(id).active, "gold {id}");
    }
    // Soldier 58 walks 10-point path 11 from wp 9 to wp 0, where `[Face(7), Post]` (op 7: `0x41032f` →
    // `0x418600(0xffff)`) keeps him.
    let mut visited = BTreeSet::new();
    for _ in 0..1000 {
        m.run(1);
        if let Some(p) = m.entity(58).path {
            let at = m.scene.sprites[m.sprite(58)].pos;
            let path = m.scene.mission.paths[usize::from(p)].iter().enumerate();
            let near = |wp: Point| dist(wp, (at.0 as f32, at.1 as f32)) <= 12.0;
            visited.extend(path.filter(|(_, w)| near((w.x as f32, w.y as f32))).map(|(i, _)| i));
        }
    }
    let at = |m: &Run, i: usize| m.scene.sprites[m.sprite(i)].pos;
    let before: Vec<_> = (46..=58).map(|i| at(&m, i)).collect();
    for i in 46..=58 {
        let e = m.entity(i);
        assert_eq!(e.kind, EntityKind::Soldier, "actor {i}");
        assert!(!e.ai_locked && !e.scripted && e.moving.is_none(), "soldier {i} still held by the script");
        assert!(!m.npc(m.sprite(i)).locked, "soldier {i} AI locked");
        assert!(e.path.is_some(), "soldier {i} has a patrol path");
    }
    m.run(500);
    for (i, b) in (46..=58).zip(before) {
        // Everybody but 58 has a one-point guard post.
        let path = &m.scene.mission.paths[usize::from(m.entity(i).path.unwrap())];
        assert_eq!(path.len() == 1, i != 58);
        let d = |p: (i32, i32)| dist((p.0 as f32, p.1 as f32), (path[0].x as f32, path[0].y as f32));
        let now = d(at(&m, i));
        assert!(now <= 8.0 || (i != 58 && now < d(b)), "soldier {i} neither on nor walking to his post: {now}");
    }
    assert!(visited.len() >= 8 && visited.contains(&0) && visited.contains(&9), "{visited:?}");

    assert!((37..=39).all(|i| !m.entity(i).present() && m.entity(i).ai_locked), "merry men wait off the map");
    let target = m.target("cible_merry_men02_");
    m.arrow_hits(target);
    assert!(m.run_until(25 * 20, |m| (37..=39).all(|i| m.entity(i).present())));
    m.run(2);
    for i in 37..=39 {
        let e = m.entity(i);
        assert!(!e.ai_locked && !e.scripted && !e.dead && !m.npc(m.sprite(i)).locked, "merry man {i}");
    }

    let scroll = &m.scene.world.scrolls.scrolls[4];
    assert_eq!((scroll.script.as_deref(), scroll.status), (Some("Tresor_80000134"), 1));
    let hero = m.scene.heroes()[0];
    m.scene.world.scrolls.collect_now(hero, 4, &mut m.scene.sprites);
    m.run(20);
    for id in [73, 74] {
        assert!(m.entity(id).active && !m.scene.sprites[m.sprite(id)].hidden, "gold {id} shown");
    }
    m.scene.world.bonuses.collect_now(hero, 0, &mut m.scene.sprites).expect("gold collected");
    m.run(150);
    assert_eq!(m.rt.outcome(), Some(Outcome::Victory));
}

/// H12's beggar takes 50 gold from a named hero (order 125), reveals list 0 (status 1, mirrored into
/// `GetScrollStatus`) and counts the payment; under 50 gold he refuses.
#[test]
fn h12_beggar_sells_scroll_locations() {
    let Some((mut m, beggar, h)) = hero_at_h12_beggar(80.0) else { return };
    let b = m.scene.world.beggars.beggars[beggar].clone();
    assert_eq!(b.info.len(), 10);
    let list0: Vec<usize> = b.info[0].iter().map(|&s| s as usize).collect();
    m.scene.actions.purse = 30;
    assert_eq!(m.scene.beggar_cursor(h, b.sprite), Some(false));
    assert!(m.scene.order_give_money(h, b.sprite).is_err());
    m.scene.actions.purse = 120;
    assert_eq!(m.scene.beggar_cursor(h, b.sprite), Some(true));
    m.scene.order_context(h, b.sprite, false).expect("give money order");
    let crate::world::BeggarEvent::Paid { hero, beggar: seller, revealed, bark, priority } = wait_for_payment(&mut m);
    assert_eq!((hero, seller, priority), (h, b.sprite, crate::world::BEGGAR_BARK_PRIORITY));
    assert_eq!((m.scene.actions.purse, m.scene.world.beggars.beggars[beggar].paid), (70, 1));
    assert_eq!(revealed, list0);
    assert!([99, 101].contains(&bark), "bark {bark}");
    m.rt.tick(&mut m.scene);
    for s in list0 {
        assert_eq!(m.scene.world.scrolls.scrolls[s].status, 1, "scroll {s}");
        let e = m.rt.host.world.slot_entity(EntityKind::Scroll, s).unwrap();
        assert_eq!(m.entity(e).scroll_status, 1, "scroll {s}");
    }
}

/// (mission, index of the first beggar who knows something, a named hero `dx` px from him): the guards on the
/// way would knock the hero out.
fn hero_at_h12_beggar(dx: f32) -> Option<(Run, usize, usize)> {
    let mut m = running("H12_Not_MP", 0)?;
    let beggar = m.scene.world.beggars.beggars.iter().position(|b| !b.info[0].is_empty()).unwrap();
    let named = |h: &usize| m.scene.actions.heroes.get(h).and_then(|x| x.stats.as_ref()).is_some_and(|st| st.named);
    let h = m.scene.heroes().into_iter().find(named).expect("a named hero");
    m.place_near(h, m.scene.world.beggars.beggars[beggar].sprite, (dx, 0.0));
    Some((m, beggar, h))
}

fn wait_for_payment(m: &mut Run) -> crate::world::BeggarEvent {
    let mut paid = None;
    m.run_until(1000, |m| {
        paid = m.scene.world.beggars.drain_events().pop();
        paid.is_some()
    });
    paid.expect("the hero pays the beggar")
}

/// Beggars debit the band money (`FUN_00452030(1)` / `FUN_00450b60(1, -50)`), which goes back into
/// `Campaign::money` after the mission.
#[test]
fn beggar_uses_campaign_money_and_deducts_back_to_campaign() {
    let Some((mut m, beggar, h)) = hero_at_h12_beggar(30.0) else { return };
    let mut campaign = crate::campaign::Campaign::load(&test_game_data().unwrap(), 1).unwrap();
    campaign.money = 100;
    let mut flow = crate::game::GameFlow::new(Some(campaign));
    flow.in_campaign = true;
    m.scene.campaign_money = Some(100);
    assert_eq!(m.scene.actions.purse, 0);
    let b = m.scene.world.beggars.beggars[beggar].sprite;
    assert_eq!(m.scene.beggar_cursor(h, b), Some(true));
    m.scene.order_give_money(h, b).expect("give money order with campaign money");
    wait_for_payment(&mut m);
    assert_eq!((m.scene.actions.purse, m.scene.band_money(), m.rt.host.purse), (-50, 50, -50));
    assert_eq!(m.scene.beggar_cursor(h, b), Some(true));
    m.scene.actions.purse -= 50;
    assert_eq!(m.scene.band_money(), 0);
    assert_eq!(m.scene.beggar_cursor(h, b), Some(false));
    assert!(m.scene.order_give_money(h, b).is_err());
    flow.absorb_script(&mut m.rt, &m.scene);
    assert_eq!(flow.campaign.as_ref().unwrap().money, 50);
}

/// `ActivatePatch` on an `a1` patch (`FUN_00550150`) only starts group 149; `patch+0`, the FACE / WOAW lists and
/// the door flags change when it ends (`FUN_004aa2f0` → `FUN_00550070`). A second call completes it at once
/// (`0x550158..0x55016b`) and a one-shot patch then ignores the rest (`0x550179`) [bin].
#[test]
fn patch_activation_waits_for_group_149() {
    let Some(Run { scene: mut s, .. }) = mission("H01_Lin_VL") else { return };
    let find = |s: &Scene, name: &str| s.world.patches.patches.iter().position(|p| p.name == name).unwrap();
    let (bridge, mechanism) = (find(&s, "Lincoln - Pont_levis"), find(&s, "Lincoln - mecanisme"));
    let sprite = s.world.patches.patches[bridge].sprite.unwrap();
    let len = crate::anim::group_ticks(&s.sprites[sprite].object().groups[1]);
    let (masks, doors) = (s.world.patches.mask_enabled.clone(), s.world.patches.door_flags.clone());
    let state = |s: &Scene, p: usize| (s.is_patch_active(p), s.world.patches.patches[p].opening);
    assert_eq!(s.activate_patch(bridge, 10), Some(false));
    assert_eq!(state(&s, bridge), (false, true));
    assert_eq!(s.world.patches.mask_enabled, masks);
    s.world.step(10 + len - 1, &mut s.sprites, s.nav.as_mut());
    assert_eq!(state(&s, bridge), (false, true));
    s.world.step(10 + len, &mut s.sprites, s.nav.as_mut());
    assert_eq!(state(&s, bridge), (true, false));
    assert_ne!(s.world.patches.mask_enabled, masks);

    // The mechanism owns doors 11..=16.
    assert_eq!(s.activate_patch(mechanism, 20), Some(false));
    assert_eq!(s.world.patches.door_flags, doors);
    assert_eq!(s.activate_patch(mechanism, 21), Some(true));
    assert_eq!(state(&s, mechanism), (true, false));
    let swapped = s.world.patches.door_flags.clone();
    assert_ne!(swapped, doors);
    assert_eq!(s.activate_patch(mechanism, 22), Some(true));
    assert_eq!(s.world.patches.door_flags, swapped);
    // `DeactivatePatch` (`FUN_00550220`) is immediate.
    assert!(s.set_patch_active(mechanism, false, 30));
    assert!(!s.is_patch_active(mechanism));
    assert_eq!(s.world.patches.door_flags, doors);
}

/// Sherwood entered with `reserve` and `relics`, whose items msg 1001 lays out.
fn sherwood(reserve: [u32; 9], relics: &[u32]) -> Option<Run> {
    let mut m = mission("Sherwood")?;
    m.rt.host.hq.in_hq = true;
    m.rt.host.hq.reserve = reserve.map(|n| n.try_into().unwrap()).to_vec();
    m.rt.host.hq.relics = relics.iter().map(|&r| r.try_into().unwrap()).collect();
    m.rt.host.messages.push_back(Message { target: None, msg: 1001, a1: 0, a2: 0 });
    m.run(5);
    Some(m)
}

/// Each item sector's reserve lies on its #200 points in piles of `min(5, left)` (`0x580b70`); what heroes pick up
/// leaves the reserve (`0x580430`) [bin].
#[test]
fn sherwood_reserve_piles_and_recount() {
    let Some(mut m) = sherwood([12, 0, 0, 0, 0, 0, 0, 0, 3], &[]) else { return };
    let base = m.scene.world.bonuses.base_count();
    let laid = &m.scene.world.bonuses.bonuses[base..];
    let piles: Vec<(u16, u16)> = laid.iter().map(|p| (p.kind, p.value)).collect();
    assert_eq!(piles, [(0, 5), (0, 5), (0, 2), (7, 3)], "arrows, wasps' nests (sector 8)");
    for p in laid {
        let sp = &m.scene.sprites[p.sprite.unwrap()];
        assert_eq!((sp.hidden, sp.pos), (false, (i32::from(p.x), i32::from(p.y))));
    }
    let left = m.rt.host.hq.reserve_left.clone().unwrap();
    assert_eq!((left[0], left[1], left[8]), (12, 0, 3));
    let hero = m.scene.heroes()[0];
    m.scene.world.bonuses.collect_now(hero, base, &mut m.scene.sprites);
    m.run(2);
    assert_eq!(m.rt.host.hq.reserve_left.as_ref().unwrap()[0], 7);
    assert_eq!(m.scene.world.bonuses.bonuses.len(), base + 4, "laid out once");
}

/// The relics (`campaign+0x84`, in order) lie one per sector-12 #200 point (`0x580e80`) [bin]; the engine shows a
/// relic listed twice once and keeps them out of reach (picking one up would push it again, `0x497ade`) [eng].
#[test]
fn sherwood_lays_collected_relics_as_trophies() {
    let Some(mut m) = sherwood([0; 9], &[3, 0, 3]) else { return };
    let world = &m.rt.host.world;
    let points: Vec<_> = m.rt.host.production[&12].2.iter().filter_map(|&h| world.location_pos(h)).collect();
    assert_eq!(points.len(), 7);
    let at = |i: usize| (points[i].0.round() as u16, points[i].1.round() as u16);
    let bonuses = &m.scene.world.bonuses;
    let base = bonuses.base_count();
    let laid: Vec<_> = bonuses.bonuses[base..].iter().map(|b| (b.kind, (b.x, b.y))).collect();
    assert_eq!(laid, [(15, at(0)), (12, at(1))], "RELIC_Stamp then RELIC_Ampulla");
    for (i, b) in bonuses.bonuses.iter().enumerate().skip(base) {
        assert!(!m.scene.sprites[b.sprite.unwrap()].hidden && bonuses.is_trophy(i));
        assert_eq!(m.scene.bonus_at((f32::from(b.x), f32::from(b.y) - 4.0)), None);
    }
    let hero = m.scene.heroes()[0];
    assert!(m.scene.world.bonuses.collect_now(hero, base, &mut m.scene.sprites).is_none());
    m.run(2);
    assert_eq!(m.scene.world.bonuses.bonuses.len(), base + 2, "laid out once");
}

/// `DeclareAsCombatTrainer` (#214, `FUN_00579160`) sets `+0x496`: blows leave health and KO meter (`0x471e54`,
/// `0x482203`) [bin].
#[test]
fn sherwood_combat_trainer_is_invulnerable() {
    let Some(mut m) = running("Sherwood", 3) else { return };
    assert!(m.entity(21).combat_trainer);
    let s = m.sprite(21);
    assert!(m.scene.actions.invulnerable.contains(&s));
    let vitals = |m: &Run| (m.scene.actions.npcs[&s].health, m.scene.actions.npcs[&s].ko_meter);
    let before = vitals(&m);
    m.scene.on_npc_hit(s, None, Hit { health: 40, ko: 200 });
    assert_eq!(vitals(&m), before);
}

/// S01's merry men are TOTO actors, i.e. player characters (`FUN_004d8460` files every element with
/// `type & 0xf == 0xc` in the PC list `+0x4940`). Cutting one loose (`MMaTarget.ActivatedBySword` → msg 1) puts him on
/// the map and `AddPCToGang`s him.
#[test]
fn s01_untied_merry_man_joins_as_controllable_hero() {
    let Some(mut m) = running("S01_Not_VL", 20) else { return };
    let mm = 100;
    assert_eq!(m.entity(mm).kind, EntityKind::Pc);
    let s = m.sprite(mm);
    assert_eq!(m.scene.sprites[s].kind, crate::scene::SpriteKind::Hero);
    assert!(m.scene.sprites[s].hidden && !m.scene.heroes().contains(&s), "removed at start");
    let (target, hero) = (m.target("MMaTarget"), m.scene.heroes()[0]);
    m.scene.world.targets.events.push(TargetEvent::Interact { target, hero, kind: TargetInteractKind::Lever });
    // Robin would have cleared the prison guards first.
    m.scene.ai.enabled = false;
    m.run(200);
    assert!(m.entity(mm).present() && !m.entity(mm).scripted);
    assert!(m.scene.heroes().contains(&s) && m.scene.actions.heroes.contains_key(&s));
    assert!(m.rt.host.hq.gang_added.contains(&crate::campaign::pc_index("MerryManA").unwrap()));
    let from = m.scene.feet_of(s);
    let nav = m.scene.nav.as_ref().unwrap();
    let area = nav.resolve(from, None, 32).unwrap().0;
    let goal = [(40.0, 0.0), (-40.0, 0.0), (0.0, 25.0), (0.0, -25.0)]
        .iter()
        .map(|d| (from.0 + d.0, from.1 + d.1))
        .find(|&p| nav.resolve(p, None, 4).is_some_and(|(a, _)| a == area))
        .expect("walkable spot next to the merry man");
    assert_eq!(m.scene.order_move(&[s], goal, false), 1);
    m.run(80);
    assert!(dist(m.scene.feet_of(s), from) > 15.0);
}

/// `FUN_0047b760` checks a bow shot at a non-human target with the SPOK forest byte `[level+0x4aa8]`
/// (`FUN_0047b8a0`), which doubles the range. Out of range the cursor is red (`FUN_004dd410` → `CUR 0x113`) and the
/// click posts no order (`FUN_004df070`). The zoomed-out pick aid finds the target but never extends the range.
#[test]
fn embtut_forest_bow_targets_use_double_range() {
    use crate::ui::CursorKind;
    let gd = game_data!();
    let mut m = running("EmbTut_FoC_EC", 0).unwrap();
    assert!(m.scene.level.forest);
    let sys = crate::text::TextSystem::load(&gd).unwrap();
    let hud = crate::ui::Hud::new(&gd, &sys, &m.scene).unwrap();
    let robin = m.robin();
    let slot = m.target("cible_merry_men02_");
    let target = m.scene.world.targets.targets[slot].sprite.unwrap();
    let base = m.scene.shoot_range_of(robin);
    assert_eq!(m.scene.shoot_range_at(robin, target), 2.0 * base);
    assert_eq!(m.scene.shoot_range_at(robin, m.sprite(46)), base, "humans keep the plain range");

    let d = |m: &Run| crate::actions::bow_dist(m.scene.feet_of(robin), m.scene.feet_of(target));
    let cursor = |m: &Run, p, tick| crate::game::context_cursor(&m.scene, &hud, &[robin], Some(Order::Shoot), p, tick);
    let (x, y, w, h) = crate::scene::sprite_rect_at(&m.scene.sprites[target], &m.scene.frame_sizes, 0).unwrap();
    let on_board = (x + (w / 2.0).floor() + 0.5, y + (h / 3.0).floor() + 0.5);
    assert_eq!(m.scene.target_at_tick(on_board, 0), Some(slot));
    assert!(d(&m) > 2.0 * base && !m.scene.target_in_bow_range(robin, target));
    assert_eq!(cursor(&m, on_board, 0), CursorKind::TargetRed);
    assert_eq!(m.scene.order_shoot_target(robin, target), Err("out of range"));
    let from = m.scene.feet_of(robin);
    for t in 1..60 {
        m.scene.step(t);
    }
    assert_eq!(m.scene.feet_of(robin), from, "Robin does not walk into range");
    let off = (x + w + 6.0, y + h / 2.0);
    m.scene.pick_slack = crate::scene::PickSlack::for_zoom(0.5);
    assert_eq!(m.scene.target_at_tick(off, 0), Some(slot));
    assert_eq!(cursor(&m, off, 0), CursorKind::TargetRed);
    m.scene.pick_slack = crate::scene::PickSlack::for_zoom(1.0);
    assert_eq!(m.scene.target_at_tick(off, 0), None);

    // Just inside the doubled range.
    let goal = m.scene.feet_of(target);
    assert!(m.scene.order_move(&[robin], goal, false) >= 1);
    m.run_until(3000, |m| d(m) < 2.0 * base - 20.0);
    m.scene.order_stop(&[robin]);
    m.run(40);
    assert!(m.scene.target_in_bow_range(robin, target), "{}", d(&m));
    assert_eq!(cursor(&m, on_board, m.rt.tick), CursorKind::Target);
    let from = m.scene.feet_of(robin);
    m.scene.order_shoot_target(robin, target).expect("shoot the cage target");
    let hit = (m.rt.tick + 1..).take(1500).any(|t| {
        m.scene.step(t);
        let events = &m.scene.world.targets.events;
        events.iter().any(|e| matches!(e, TargetEvent::Arrow { target, .. } if *target == slot))
    });
    assert!(hit && d(&m) > base);
    assert!(dist(m.scene.feet_of(robin), from) < 1.0, "shot where he stood");
}

/// The archers freed by `cible_hidden_archer02` are `MerryManBow` soldiers with a bow (ranged record 1, 250 px).
#[test]
fn embtut_freed_hidden_archers_shoot_guards() {
    let Some(mut m) = running("EmbTut_FoC_EC", 0) else { return };
    let target = m.target("cible_hidden_archer02_");
    m.arrow_hits(target);
    m.run(80);
    let archer = m.sprite(40);
    assert!(m.entity(40).present() && !m.entity(40).ai_locked && m.npc(archer).ranged);
    let (at, sp) = (m.scene.feet_of(archer), m.scene.sprites[archer].motion.as_deref().unwrap());
    let v = crate::anim::dir_vector(sp.dir);
    let nav = m.scene.nav.as_ref().unwrap();
    let ahead = (at.0 + v.0 * 120.0, at.1 + v.1 * 120.0);
    let (area, p) = nav.resolve(ahead, Some(sp.layer), 64).expect("walkable spot facing the archer");
    let layer = nav.areas[area].layer;
    m.place_in(m.sprite(53), p, Some(area), layer);
    let bow = [sub::BOW_LOADING, sub::BOW_AIMING, sub::BOW_SHOOTING];
    assert!(m.run_until(520, |m| bow.contains(&m.npc(archer).sub)), "sub {:#x}", m.npc(archer).sub);
}

/// `SetProperty(_, 3, 0)` sets the KO meter (`0x572300` case 3); `FUN_00471c00` gets a character up below 30.
#[test]
fn ko_meter_write_zero_gets_a_knocked_out_npc_up() {
    let Some(mut m) = running("H07_Not_MK", 3) else { return };
    let s = m.sprite(140);
    let n = m.scene.actions.npcs.get_mut(&s).unwrap();
    (n.ko_meter, n.state) = (300, NpcState::KnockedOut { until: u64::MAX });
    m.rt.host.vital_writes.push((140, 3, 0));
    m.run(2);
    let n = &m.scene.actions.npcs[&s];
    assert!(!matches!(n.state, NpcState::KnockedOut { .. }) && n.ko_meter < 30, "{:?}", n.state);
}

/// `SetProperty(_, 2, v)` sets the life as given (`FUN_00482150`): 250 above the maximum stays 250, and 0 kills.
#[test]
fn life_write_is_taken_as_given_and_zero_kills() {
    let Some(mut m) = running("H07_Not_MK", 3) else { return };
    let s = m.sprite(140);
    m.rt.host.vital_writes.push((140, 2, 250));
    m.run(1);
    assert_eq!(m.scene.actions.npcs[&s].health, 250);
    m.rt.host.vital_writes.push((140, 2, 0));
    m.run(2);
    let n = &m.scene.actions.npcs[&s];
    assert!(n.state == NpcState::Dead && n.health <= 0, "{:?} {}", n.state, n.health);
}

/// The least team the team screen lets go, merry men where they will do, does not lose a mission at once
/// (H02 wants 27 tie up and 25 / 26 carry, `0x57b9d4`).
#[test]
fn least_team_does_not_lose_at_once() {
    let Some(gd) = test_game_data() else { return };
    let mut c = crate::campaign::Campaign::load(&gd, 1).unwrap();
    c.band = (0..10).map(|p| c.new_member(p)).collect();
    let missions: Vec<_> = c.missions.iter().filter(|m| m.playable() && !m.file.eq_ignore_ascii_case("Sherwood")).cloned().collect();
    let mut men = 0;
    for m in &missions {
        let mut team: Vec<u32> = m.pcs.clone();
        if team.is_empty() {
            team.push(0);
        }
        for &skill in &m.required_skills {
            if !team.iter().any(|&p| c.member_has_skill(p as usize, skill)) {
                team.push((0..10).rev().find(|&p| c.member_has_skill(p as usize, skill)).expect("someone with the skill"));
            }
        }
        men += team.iter().filter(|&&p| p >= crate::campaign::FIRST_MERRY_MAN).count();
        let names: Vec<String> = team.iter().map(|&p| crate::campaign::PC_PROFILES[p as usize].to_string()).collect();
        let scene = Scene::load_with_team(&gd, &m.file, Some(&names)).unwrap();
        let Some(mut rt) = ScriptRuntime::load(&gd, &scene).unwrap() else { continue };
        rt.popup_auto_close = Some(5);
        let mut run = Run { scene, rt };
        run.rt.start(&run.scene);
        run.rt.apply(&mut run.scene);
        run.run(100);
        assert_ne!(run.rt.outcome(), Some(Outcome::Defeat), "{} with {names:?}", m.file);
    }
    assert!(men > 5, "merry men should fill places: {men}");
}

/// H10's `DuelZone.EnterZone` makes every PC but the main one unavailable (#38); `CheckVictoryCondition` then tests
/// `#253(26) || #253(25)`. #253 (`0x57b800`) has no availability test: no defeat.
#[test]
fn h10_duel_zone_is_not_a_defeat() {
    let Some(mut m) = running("H10_Yor_VL", 30) else { return };
    // The duel is armed at story stage 2 (global 0).
    m.call(1, &[0, 2]);
    let main = unhandle(m.call(211, &[]) as u32, tag::ACTOR).expect("GetMainPC");
    let (p, layer) = m.zone("DuelZone");
    m.place(m.sprite(main), p, layer);
    let mut unavailable = false;
    m.run_until(25 * 8, |m| {
        unavailable |= m.rt.host.world.pcs.iter().any(|&e| e != main && !m.entity(e).character_available);
        false
    });
    assert!(unavailable, "DuelZone.EnterZone did not run");
    assert_ne!(m.rt.outcome(), Some(Outcome::Defeat));
}

/// #253 (`0x57b800`): a PC is out only when dead (PC vtable `+0x48` = `0x470160`, health < 1).
#[test]
fn pc_action_253_counts_knocked_out_but_not_dead_pcs() {
    let Some(mut m) = running("H10_Yor_VL", 10) else { return };
    let action = (0..30).find(|&a| m.call(253, &[a]) != 0).expect("some PC action");
    let mut with = m.rt.host.world.pcs.clone();
    with.retain(|&e| m.rt.host.pc_has_action(e, action));
    with.iter().for_each(|&e| m.entity_mut(e).ko = true);
    assert_ne!(m.call(253, &[action]), 0);
    with.iter().for_each(|&e| m.entity_mut(e).dead = true);
    assert_eq!(m.call(253, &[action]), 0);
    assert_ne!(m.call(210, &[action]), 0, "#210 has no state test");
}

/// Tac03's `Officier.FilterAIEvent` answers `EVENT-GOTHIT` (code 13) with message 1002 to the reinforcements.
#[test]
fn tac03_officer_hit_calls_reinforcements() {
    let Some(mut m) = running("Tac03_FoC_MP", 10) else { return };
    let mut missing = vec![89, 90, 99, 91, 98, 95, 97];
    assert!(missing.iter().all(|&e| !m.entity(e).present()));
    let (officer, hero) = (m.sprite(m.named("Officier")), m.scene.heroes()[0]);
    m.scene.on_npc_hit(officer, Some(hero), Hit { health: 1, ko: 0 });
    m.run_until(25 * 40, |m| {
        missing.retain(|&e| !m.entity(e).present());
        missing.is_empty()
    });
    assert!(missing.is_empty(), "never entered: {missing:?}");
}

/// S04's VIPs drop `EVENT-VIEW` / `HEAR` / `SEES-SHADOW` in `FilterAIEvent`; without the filter Prince John sees the
/// hero before him.
#[test]
fn s04_vip_is_blind_to_heroes() {
    for filtered in [false, true] {
        let Some(mut m) = running("S04_Der_EC", 5) else { return };
        let vip = m.named("PrinceJohn");
        // `ProcessMessage` brings him in with `Activate`, `UnBlip`, `UnlockAI`.
        for native in [114, 99, 135] {
            m.call(native, &[actor(vip)]);
        }
        let s = m.sprite(vip);
        let i = m.scene.ai.npc_of(s).unwrap();
        let hero = m.scene.heroes()[0];
        let mut seen = 0;
        for _ in 0..25 * 4 {
            // The opening scene keeps re-locking him.
            let e = m.entity_mut(vip);
            (e.ai_locked, e.scripted, e.anim) = (false, false, None);
            m.scene.ai.set_locked(s, false);
            let (at, f) = (m.scene.feet_of(s), m.scene.ai.view(&m.scene, i).forward());
            let ahead = (at.0 + f.0 * 45.0, at.1 + f.1 * 45.0 / crate::ai::perception::Y_STRETCH);
            m.place(hero, ahead, m.scene.sprites[s].motion.as_deref().unwrap().layer);
            let t = m.rt.tick + 1;
            step_scene(&mut m.scene, filtered.then_some(&mut m.rt), t);
            seen += m.scene.ai.events.iter().filter(|e| matches!(e, AiEvent::Detected { npc, .. } if *npc == i)).count();
            m.rt.tick(&mut m.scene);
            m.rt.apply(&mut m.scene);
        }
        assert!(m.rt.errors.is_empty(), "{:?}", m.rt.errors);
        assert_eq!(seen > 0, !filtered);
    }
}

/// H05's `J_Arbalet01b` passes only `EVENT-GET-ARROW` (code 31): message 17 starts the "FuiteGuy" scene
/// (`SetNPCCustomValue(53, 1, 1)`).
#[test]
fn h05_crossbowman_arrow_starts_escape_scene() {
    let Some(mut m) = running("H05_Lin_EC", 5) else { return };
    assert_eq!(m.entity(53).custom.get(&1), None);
    let (victim, shooter) = (m.sprite(m.named("J_Arbalet01b")), m.scene.heroes()[0]);
    let hit = crate::actions::ArrowHit { victim, shooter, from: (0.0, 0.0), layer: 0 };
    m.scene.actions.stimuli.arrow_hits.push(hit);
    m.run(25);
    assert_eq!(m.entity(53).custom.get(&1), Some(&1));
}

/// `SetAIState(soldier, 7)` (`0x575c80` → `vfunc +0x10(1, 0xe)`) is `(DEFAULT, SCRIPT-DRIVEN)`: `GetAIState` reads 1
/// and he stands at the end of the way he was on until `SetAIState(soldier, 1)`; the state change does not halt him
/// (`FUN_00434e20`).
#[test]
fn set_ai_state_is_respected() {
    let Some(mut m) = running("S04_Der_EC", 60) else { return };
    let free = |e: &Entity| {
        e.kind == EntityKind::Soldier && e.present() && !e.ai_locked && !e.scripted && e.moving.is_none()
    };
    let mut entities = m.rt.host.world.entities.iter().enumerate().filter(|(_, e)| free(e));
    let (e, s) = entities
        .find_map(|(i, e)| e.sprite.filter(|&s| m.npc(s).path.is_some() && m.moving(s)).map(|s| (i, s)))
        .expect("a patrolling soldier");
    assert_eq!(m.call(125, &[actor(e), 7]), 1);
    assert_eq!(m.call(125, &[actor(e), 4]), 0, "4 (menacing) is a script error");
    m.run(3);
    assert_eq!((m.npc(s).sub, m.entity(e).ai_state), (sub::SCRIPT_DRIVEN, 1));
    for _ in 0..200 {
        if !m.moving(s) {
            break;
        }
        m.run(10);
    }
    let at = m.scene.feet_of(s);
    m.run(50);
    assert_eq!(m.npc(s).sub, sub::SCRIPT_DRIVEN);
    assert!(dist(at, m.scene.feet_of(s)) < 2.0, "the soldier walked on");
    assert_eq!(m.call(125, &[actor(e), 1]), 1);
    m.run(3);
    assert_ne!(m.npc(s).sub, sub::SCRIPT_DRIVEN);
}

#[test]
fn objective_done_only_on_transition() {
    let Some(mut m) = mission("H02_Not_EC") else { return };
    m.call(26, &[7, 1]);
    m.call(27, &[7]);
    m.call(27, &[7]);
    let done = |e: &UiEvent| *e == UiEvent::ObjectiveDone { text: 7 };
    assert_eq!(m.rt.take_ui_events().iter().filter(|e| done(e)).count(), 1);
}

#[test]
fn finalize_runs_once() {
    let Some(mut m) = running("Emb01_FoA_EC", 1) else { return };
    assert!(!m.rt.finalized);
    m.rt.host.mission_end_state = 0;
    m.rt.finalize(1);
    assert!(m.rt.finalized);
    assert_eq!(m.rt.host.mission_end_state, 1, "Emb01 Finalize = SetMissionEndState(1)");
    m.rt.host.mission_end_state = 5;
    m.rt.finalize(1);
    assert_eq!(m.rt.host.mission_end_state, 5);
}

/// Every waypoint with a script class is a `Program::Script` point, and an NPC standing on a scripted wp 0 when it
/// is given that path reports `ReachPoint` for it.
#[test]
fn reach_point_fires_on_first_waypoint() {
    let gd = game_data!();
    let mut checked = false;
    for name in missions(&gd) {
        let mut m = Run::load(&gd, &name);
        for &(path, wp) in m.rt.waypoints.keys() {
            let p = m.scene.ai.rails.get(path).and_then(|r| r.get(wp));
            let scripted = p.is_some_and(|p| matches!(p.program, crate::ai::rail::Program::Script(_)));
            assert!(scripted, "{name}: waypoint {path}/{wp}");
        }
        let free = |n: &&Npc| {
            let sp = &m.scene.sprites[n.sprite];
            n.role == Role::Guard && n.main == main_state::DEFAULT && sp.motion.is_some() && !sp.hidden
        };
        let (false, Some(path), Some(s)) = (
            checked,
            m.rt.waypoints.keys().filter(|k| k.1 == 0).map(|k| k.0).min(),
            m.scene.ai.npcs.iter().filter(free).map(|n| n.sprite).min(),
        ) else {
            continue;
        };
        m.place(s, m.scene.ai.rails[path][0].pos, m.scene.sprites[s].motion.as_deref().unwrap().layer);
        crate::ai::with_ai(&mut m.scene, |ai, scene| {
            ai.set_locked(s, false);
            ai.set_patrol_path(scene, s, path);
        });
        let reached = |e: &AiEvent| matches!(*e, AiEvent::ReachPoint { sprite, path: p, wp: 0 } if (sprite, p) == (s, path));
        checked = (1..50).any(|t| {
            m.scene.step(t);
            m.scene.ai.events.iter().any(reached)
        });
        assert!(checked, "{name}: wp 0 of path {path}");
    }
    assert!(checked, "no mission with a scripted wp 0 and a free soldier");
}

/// `H07_Not_MK` (Silver Arrow) won with player-level orders only:
/// 1. `SetInvisible(Robin, 1)` is AI stealth only (`actor+0x23e`, `0x489021`). One bow shot at `Target_concours_01`:
///    anim 211, msg 3: phase 2, objective 0 done, objective 1 added. The Sheriff walks path 0, whose waypoint 23
///    sends msg 5: phase 3, `SetInvisible(Robin, 0)`, `RecordPlayDialog(0)` = `.red` dialogue 0 (order 0xc →
///    `FUN_0052b100`), not a hint popup.
/// 2. The duel: the Sheriff's `ActionChange` (`FUN_00403190` ← `0x4644f4`) makes him flee at <= 150 health (msg 6:
///    phase 5, dialogue 2, soldiers unlocked).
/// 3. Robin runs to Marian's balcony (`DIalogMarianne`, area 53, msg 22), only reachable through building 56
///    (doors 93 and 94), whose inner sides lie off the walk mesh (`NavMesh::add_interior`).
/// 4. Both run out of town (`Zone_de_sortie_sud`, msgs 28/30).
#[test]
fn h07_silver_arrow_won_with_player_orders() {
    let Some(mut m) = mission("H07_Not_MK") else { return };
    let phase = |m: &Run| m.startup_var(2);
    let robin_entity = m.rt.host.world.pcs[0];
    let (robin, sheriff) = (m.sprite(robin_entity), m.sprite(140));

    assert!(m.run_until(800, |m| phase(m) == 1 && !m.rt.host.user_locked), "the intro ends");
    assert!(m.entity(robin_entity).invisible && !m.scene.sprites[robin].hidden);
    assert_eq!(m.startup_var(19), 12, "iNumberOfArrowAtTheBeginning = property 0");
    let target = m.target("Target_concours_01");
    let target_sprite = m.scene.world.targets.targets[target].sprite.unwrap();
    m.scene.order_shoot_target(robin, target_sprite).expect("shoot the contest target");
    let mut checked_hit = 0;
    assert!(m.run_until(1500, |m| {
        // Game.exe has no bowstring noise.
        assert!(phase(m) >= 2 || !m.scene.actions.stimuli.noises.iter().any(|n| n.source == robin));
        checked_hit += u32::from(phase(m) == 2);
        if checked_hit == 25 {
            let e = m.rt.host.world.slot_entity(EntityKind::Target, target).unwrap();
            assert_eq!(m.entity(e).anim.map(|a| a.id), Some(211));
            assert!(m.rt.host.objectives.iter().any(|o| o.text == 0 && o.done));
            assert!(m.rt.host.objectives.iter().any(|o| o.text == 1));
        }
        phase(m) == 3
    }));
    assert!(checked_hit > 25);
    assert!(!m.entity(robin_entity).invisible && m.rt.popup().is_none());
    assert_eq!(m.rt.host.dialog_boxes, [0]);

    // Whoever else fights Robin gets an answer when the Sheriff is out of it.
    let fight = |m: &mut Run| {
        let me = m.scene.feet_of(robin);
        let active = |v: usize| m.scene.npc_state(v) == Some(NpcState::Active);
        let foes = m.scene.ai.npcs.iter().filter(|n| n.target == Some(robin) && active(n.sprite)).map(|n| n.sprite);
        let nearest = foes.min_by_key(|&v| dist(me, m.scene.feet_of(v)) as i32);
        if let Some(v) = Some(sheriff).filter(|&v| active(v)).or(nearest)
            && !m.scene.hero_down(robin)
            && !m.scene.actions.heroes[&robin].busy()
        {
            let _ = m.scene.order_action(robin, Order::Sword, v);
        }
    };
    m.run_until(4000, |m| {
        if m.rt.tick.is_multiple_of(5) {
            fight(m);
        }
        phase(m) != 3 || m.scene.hero_down(robin)
    });
    assert_eq!(phase(&m), 5, "robin has {} health", m.scene.actions.heroes[&robin].health);
    m.run(20);
    assert!(!m.entity(140).dead);
    assert_eq!(m.rt.host.dialog_boxes, [0, 2]);
    assert!(!m.entity(146).ai_locked, "LockAllSoldierAI(0)");

    let (p, layer) = m.zone("DIalogMarianne");
    let (area, p) = m.scene.nav.as_ref().unwrap().resolve(p, Some(layer), 32).expect("on the walk mesh");
    let idle = |m: &Run, h: usize| {
        m.rt.tick.is_multiple_of(25) && !m.scene.hero_down(h) && !m.moving(h) && !m.scene.actions.heroes[&h].busy()
    };
    let joined = m.run_until(6000, |m| {
        if idle(m, robin) {
            m.scene.order_move_into(&[robin], area, p, true);
        }
        m.entity(136).present()
    });
    assert!(joined, "robin at {:?}", m.scene.feet_of(robin));
    let marian = m.sprite(136);

    let (exit, _) = m.zone("Zone_de_sortie_sud");
    m.run_until(12000, |m| {
        for h in [robin, marian] {
            if !m.rt.host.user_locked && idle(m, h) {
                m.scene.order_move(&[h], exit, true);
            }
        }
        m.rt.outcome().is_some()
    });
    let at = [robin, marian].map(|h| m.scene.feet_of(h));
    assert_eq!(m.rt.outcome(), Some(Outcome::Victory), "robin, marian at {at:?}");
}

/// The mission's `CAVE` tenants start indoors and stay there (`0x4145ae`); one whom the script puts into another
/// house and unlocks (S04's recruits, `0x5781f0`, `0x418c31`) comes out by its door to walk his route.
#[test]
fn house_tenants_start_indoors() {
    let Some(mut m) = running("Str03_Yor_MK", 1) else { return };
    let tenants: Vec<usize> = (81..97).map(|e| m.entity(e).sprite.unwrap()).collect();
    m.run(300);
    assert!(tenants.iter().all(|&s| m.inside(s) && m.scene.sprites[s].hidden), "Str03");
    let e = m.rt.host.world.entity_of_sprite(tenants[0]).unwrap();
    assert_eq!(m.entity(e).area_building, Some(18));

    let Some(mut m) = running("S04_Der_EC", 1) else { return };
    let man = m.entity(39).sprite.unwrap();
    m.run(100);
    assert!(m.inside(man) && m.entity(39).area_building == Some(7), "S04");
    let actor = m.call(3, &[39]);
    let house = m.call(8, &[1]);
    m.call(156, &[actor, house]);
    m.call(114, &[actor]);
    m.call(135, &[actor]);
    m.run(2);
    assert_eq!(m.entity(39).area_building, Some(1));
    assert!(m.run_until(1000, |m| !m.inside(man) && !m.scene.sprites[man].hidden), "never came out");
}

/// A hero in a building stays hidden until he comes out, remains a hero of the player, and does not act through
/// the wall: the bow is refused (`FUN_004df070`, area bit 13), a sword order first takes him out.
#[test]
fn hero_inside_a_building() {
    for name in ["H02_Not_EC", "H03_Der_MK"] {
        let Some(mut m) = running(name, 1) else { return };
        let robin = m.robin();
        let door = m.house_doors(robin)[0];
        let nav = m.scene.nav.as_ref().unwrap();
        let (out, inside) = (nav.links[door].a, nav.links[door].b);
        let (out_layer, building) = (nav.areas[out.area].layer, nav.areas[inside.area].building);
        m.scene.ai.enabled = false;
        assert_eq!(m.scene.order_move_into(&[robin], inside.area, inside.pos, true), 1, "{name}");
        assert!(m.run_until(3000, |m| m.inside(robin)), "{name}: Robin never got inside building door {door}");
        for _ in 0..50 {
            m.run(1);
            assert!(m.inside(robin) && m.scene.sprites[robin].hidden, "{name}: Robin drawn inside a building");
        }
        // #98 reads the building of his area (`0x577cf0`).
        let e = m.rt.host.world.entity_of_sprite(robin).unwrap();
        assert!(building.is_some() && m.entity(e).area_building == building, "{name}");
        assert!(m.scene.heroes().contains(&robin) && m.scene.hero_in_play(robin), "{name}");
        let enemy = (0..m.scene.sprites.len())
            .find(|&v| {
                m.scene.is_hostile_npc(v)
                    && !m.scene.sprites[v].hidden
                    && m.scene.can_order(robin, Order::Sword, v).is_ok()
            })
            .expect("an enemy");
        assert_eq!(m.scene.can_order(robin, Order::Shoot, enemy), Err("inside a building"));
        // At the wall, or at the door when the wall is too far from any walk area.
        let wall = (inside.pos.0 + 8.0, inside.pos.1);
        let stand = m.scene.nav.as_ref().unwrap().resolve(wall, Some(out_layer), 32);
        m.place_in(enemy, stand.map_or(out.pos, |_| wall), Some(out.area), out_layer);
        m.scene.order_action(robin, Order::Sword, enemy).unwrap();
        let health = m.scene.actions.npcs[&enemy].health;
        let came_out = m.run_until(400, |m| {
            if m.inside(robin) {
                let anim = m.scene.sprites[robin].anim;
                assert!(!(59..=75).contains(&anim), "{name}: sword blow {anim} from inside the house");
                assert_eq!(m.scene.actions.npcs[&enemy].health, health, "{name}: hit through the wall");
            }
            !m.inside(robin)
        });
        assert!(came_out, "{name}: Robin walks out to fight");
    }
}

/// Order 0x13 asks `0x51abe0` again at the crossing: a door locked meanwhile stops the hero, both ways.
#[test]
fn a_door_locked_on_the_way_stops_the_hero() {
    let Some(mut m) = mission("H02_Not_EC") else { return };
    m.scene.ai.enabled = false;
    let robin = m.robin();
    let nav = m.scene.nav.as_ref().unwrap();
    let mut doors = m.house_doors(robin).into_iter();
    let door = doors.find(|&li| nav.areas[nav.links[li].b.area].links.len() == 1).unwrap();
    let (out, inside) = (nav.links[door].a, nav.links[door].b);
    let mut t = 0;
    for (to, locked, ends_inside) in
        [(inside, true, false), (inside, false, true), (out, true, true), (out, false, false)]
    {
        assert_eq!(m.scene.order_move_into(&[robin], to.area, to.pos, true), 1);
        m.scene.nav.as_mut().unwrap().links[door].door_flags[0] = locked;
        for _ in 0..1500 {
            t += 1;
            m.scene.step(t);
        }
        assert!(!m.moving(robin), "still walking");
        assert_eq!(m.inside(robin), ends_inside, "locked: {locked}");
        m.scene.nav.as_mut().unwrap().links[door].door_flags[0] = false;
    }
}

/// `MakeRandomSwordTraining` (Hourglass) picks an idle, unselected PC in `Entrainement_epee` (location 222) while
/// the trainer (actor 21) stands in sword stance; element 0x32 engages him (`FUN_00472070` → `0x472d6e`) [bin].
#[test]
fn sherwood_trainer_spars_with_an_idle_pc_in_the_training_zone() {
    let gd = game_data!();
    let team = ["RobinHood".to_string(), "LittleJohn".to_string()];
    let scene = Scene::load_with_team(&gd, "Sherwood", Some(&team)).unwrap();
    let mut m = Run { rt: ScriptRuntime::load(&gd, &scene).unwrap().unwrap(), scene };
    m.run(3);
    let trainer = m.sprite(21);
    let at = m.scene.sprites[trainer].pos;
    let heroes = m.scene.campaign_heroes();
    for (k, &h) in heroes.iter().enumerate() {
        let p = (at.0 as f32 + 30.0 + 10.0 * k as f32, at.1 as f32 + 10.0);
        assert!(m.rt.host.world.locations[222].contains(p));
        m.scene.order_move(&[h], p, true);
    }
    let (mut anims, mut started) = (BTreeSet::new(), false);
    for _ in 0..800 {
        m.rt.host.selected_mask = 0;
        m.run(1);
        started |= !m.rt.host.spars.is_empty();
        anims.extend(heroes.iter().map(|&h| m.scene.sprites[h].anim).filter(|a| (59..=62).contains(a)));
        anims.extend(Some(m.scene.sprites[trainer].anim).filter(|a| (67..=75).contains(a)));
        assert!(heroes.iter().all(|h| m.scene.actions.heroes[h].health == 100), "sparring hurts nobody");
    }
    assert!(started);
    for strikes in [59..=60, 61..=62, 67..=75] {
        assert!(anims.range(strikes.clone()).next().is_some(), "{strikes:?}: {anims:?}");
    }
}

fn assert_fights(m: &Run, guard: usize) {
    let n = m.npc(guard);
    assert!(n.main >= main_state::ATTACKING && n.target.is_some(), "main {} target {:?}", n.main, n.target);
}

/// S02's `Officier_jaloux` (actor 109) in the middle of a gesture of his waypoint, AI locked (`LockAI(1)`).
fn s02_officer() -> Option<(Run, usize)> {
    let m = running("S02_Lei_MP", 1000)?;
    assert!(m.entity(109).ai_locked && m.entity(109).ai_lock_queues);
    let g = m.sprite(109);
    Some((m, g))
}

/// Tac04's digging soldier (actor 49): `SetAIState(7)` + `PlayAnimLoop(159)`, AI not locked.
fn tac04_digger() -> Option<(Run, usize)> {
    let m = running("Tac04_FoA_EC", 900)?;
    assert!(m.entity(49).scripted && !m.entity(49).ai_locked);
    let g = m.sprite(49);
    Some((m, g))
}

/// The officer sees a hero beside him, and a punch knocks him out of his gesture. One gesture lasts about 100
/// ticks.
#[test]
fn s02_scripted_officer_sees_and_falls() {
    for punch in [false, true] {
        let Some((mut m, g)) = s02_officer() else { return };
        let mut heroes = m.scene.heroes().into_iter();
        let h = heroes.find(|&h| m.scene.can_order(h, Order::Punch, g).is_ok()).unwrap();
        m.place_near(h, g, (-5.0, 20.0));
        if !punch {
            m.run(220);
            assert_fights(&m, g);
            continue;
        }
        m.scene.order_action(h, Order::Punch, g).unwrap();
        m.run(60);
        assert!(m.scene.is_down(g));
        let lying = m.scene.sprites[g].anim;
        for _ in 0..200 {
            m.run(1);
            assert_eq!(m.scene.sprites[g].anim, lying, "the body plays a script gesture");
        }
    }
}

#[test]
fn script_held_guards_react_when_struck_from_behind() {
    for (held, entity, ticks) in [(tac04_digger(), 49, 40), (s02_officer(), 109, 220)] {
        let Some((mut m, g)) = held else { return };
        let h = m.scene.heroes()[0];
        m.place_near(h, g, m.offset(g, 8, 35.0));
        m.scene.on_npc_hit(g, Some(h), Hit { health: 5, ko: 0 });
        m.run(ticks);
        assert!(entity == 109 || !m.entity(entity).scripted);
        assert_fights(&m, g);
        assert_eq!(m.npc(g).target, Some(h));
    }
}

/// The digger leaves his loop for a whistle or a body, not for noise type 0 (`FUN_00433830`); the locked officer
/// keeps a whistle for the unlock, across save and load.
#[test]
fn script_held_guards_react_to_noises_and_bodies() {
    let Some((mut m, g)) = tac04_digger() else { return };
    let p = m.scene.feet_of(g);
    let z = m.scene.ai.point3(&m.scene, g)[2];
    let (pos, game_type) = ((p.0 + 40.0, p.1), noise_type::PROJECTILE_IMPACT);
    m.scene.actions.stimuli.noises.push(Noise { pos, z, radius: 300.0, source: usize::MAX, game_type });
    m.run(10);
    assert!(m.entity(49).scripted);
    m.whistle(g);
    m.run(20);
    assert!(!m.entity(49).scripted);
    let now = m.npc(g).sub;
    let heard = [sub::HEARD_WHISTLING, sub::WATCHING_WHISTLING, sub::SEEKING_JUST_WATCHING, sub::SEEKPOINT];
    assert!(heard.contains(&now), "{now:#x}");

    let (mut m, g) = tac04_digger().unwrap();
    let other = m.sprite(53);
    m.place_near(other, g, m.offset(g, 0, 50.0));
    m.scene.on_npc_hit(other, None, Hit { health: 9999, ko: 0 });
    m.run(40);
    assert!(!m.entity(49).scripted && m.npc(g).main >= main_state::SEEKING);

    let (mut m, g) = s02_officer().unwrap();
    m.whistle(g);
    m.run(5);
    assert!(m.entity(109).ai_locked);
    let header = crate::save::SaveHeader {
        version: crate::save::SAVE_VERSION,
        mission_name: "S02_Lei_MP".into(),
        mission_title: "S02".into(),
        timestamp_secs: 0,
        sim_tick: m.rt.tick,
        in_campaign: false,
        difficulty: crate::ui::Difficulty::Medium,
    };
    let session = crate::save::SessionState::default();
    let bytes = crate::save::encode_mission_save(&header, &session, &m.scene, Some(&m.rt)).unwrap();
    let mut m = mission("S02_Lei_MP").unwrap();
    crate::save::decode_mission_save(&bytes).unwrap().restore(&mut m.scene, Some(&mut m.rt)).unwrap();
    // The gesture ends around tick 1180.
    assert!(m.run_until(215, |m| !m.entity(109).ai_locked && m.npc(g).main >= main_state::WONDERING));
}

#[test]
fn woken_npc_and_hero_clear_script_ko_and_resume_ai() {
    let Some(mut m) = running("H01_Lin_VL", 40) else { return };
    let find = |m: &Run, wanted: &dyn Fn(&Entity, usize) -> bool| {
        let entities = m.rt.host.world.entities.iter().enumerate().filter(|(_, e)| e.present());
        entities.filter_map(|(i, e)| Some((i, e, e.sprite?))).find(|&(_, e, s)| wanted(e, s)).map(|f| (f.0, f.2)).unwrap()
    };
    let (guard, g) = find(&m, &|e, s| {
        e.kind == EntityKind::Soldier && !e.ally && !e.ai_locked && !e.scripted && !m.npc(s).locked
    });
    let (hero, h) = find(&m, &|e, s| e.kind.is_pc() && m.scene.actions.heroes.contains_key(&s));
    m.knock_out(g);
    m.run(5);
    assert!(m.entity(guard).ko);
    let n = m.scene.actions.npcs.get_mut(&g).unwrap();
    (n.ko_meter, n.ko_countdown) = (1, 1);
    m.run(50);
    assert_eq!(m.scene.npc_state(g), Some(NpcState::Active));
    assert!(!m.entity(guard).ko && !m.npc(g).locked);

    m.scene.on_hero_hit(h, None, Hit { health: 0, ko: 300 });
    m.run(5);
    assert!(m.entity(hero).ko);
    let n = m.scene.actions.heroes.get_mut(&h).unwrap();
    (n.ko_meter, n.ko_countdown) = (1, 1);
    m.run(50);
    assert!(!m.scene.hero_down(h) && !m.entity(hero).ko);
}

/// H12: actor 156's waypoint sequence plays salutes (141/142) on actors 154 and 155.
#[test]
fn dead_guard_does_not_play_script_anim() {
    let Some(mut m) = running("H12_Not_MP", 50) else { return };
    let g = m.sprite(154);
    m.scene.on_npc_hit(g, None, Hit { health: 9999, ko: 0 });
    m.run(30);
    assert!(m.entity(154).dead);
    let anim = m.scene.sprites[g].anim;
    for _ in 0..2420 {
        m.run(1);
        assert_eq!(m.scene.sprites[g].anim, anim, "tick {}", m.rt.tick);
    }
}

#[test]
fn untied_guard_is_free_for_the_script() {
    let Some(mut m) = running("H12_Not_MP", 50) else { return };
    let g = m.sprite(154);
    m.knock_out(g);
    m.run(30);
    for tied in [true, false] {
        m.scene.actions.npcs.get_mut(&g).unwrap().tied = tied;
        m.run(2);
        assert_eq!(m.entity(154).tied, tied);
    }
}

/// The courtyard of the Leicester castle is raised (z 50): sight is measured from the feet, not from height 0.
#[test]
fn guard_beside_robin_on_raised_ground_is_revealed() {
    let Some(mut m) = running("S02_Lei_MP", 0) else { return };
    let (guard, robin) = (m.scene.ai.npcs[22].sprite, m.scene.heroes()[0]);
    assert!(m.scene.is_blipped(guard));
    m.place_near(robin, guard, (15.0, 26.0));
    let (a, b) = (m.scene.ai.eye_point(&m.scene, robin), m.scene.ai.eye_point(&m.scene, guard));
    assert!(a[2] > 80.0 && b[2] > 80.0, "{a:?} {b:?}");
    let free = |a, b| crate::ai::perception::line_of_sight(&m.scene.ai.prisms, |_| true, &[], a, b);
    let z = m.scene.ai.point3(&m.scene, guard)[2];
    let low = |p: [f32; 3]| [p[0], p[1] - z, p[2] - z];
    assert!(free(a, b) && !free(low(a), low(b)));
    m.run(40);
    assert!(!m.scene.is_blipped(guard));
}

/// S02's `ParchmentWill` (`SKRO[2]`) appears only when the beggar Wielfried (`OILE[1]`) is paid (`FUN_00471090` →
/// `0x4ba7a0`).
#[test]
fn s02_will_parchment_revealed_by_beggar_wielfried() {
    let Some(mut m) = running("S02_Lei_MP", 120) else { return };
    let scroll = &m.scene.world.scrolls.scrolls[2];
    assert_eq!((scroll.script.as_deref(), scroll.status), (Some("ParchmentWill_8000023c"), 0));
    let (robin, wielfried) = (m.scene.heroes()[0], &m.scene.world.beggars.beggars[0]);
    assert_eq!(wielfried.info[0], [2]);
    let wielfried = wielfried.sprite;
    let at = m.scene.feet_of(wielfried);
    m.place(robin, (at.0 + 15.0, at.1), 0);
    m.scene.actions.purse = 100;
    m.scene.beggar_paid(robin, wielfried);
    let scroll = &m.scene.world.scrolls.scrolls[2];
    assert_eq!(scroll.status, 1);
    assert!(!m.scene.sprites[scroll.sprite.unwrap()].hidden);
}

/// S02's `Prison_800001ba::EnterZone` plays dialogue 0: eight lines, each with its speaker's portrait (`0x6b0b6c`)
/// and a WAV.
#[test]
fn s02_scarlet_dialogue_has_all_eight_lines_portraits_and_wavs() {
    let gd = game_data!();
    let sys = crate::text::TextSystem::load(&gd).unwrap();
    let mut audio = crate::audio::Audio::new_offline(&gd).unwrap();
    let mut m = running("S02_Lei_MP", 5).unwrap();
    let cell = (255.0, 1045.0);
    let area = m.scene.nav.as_ref().unwrap().resolve(cell, Some(2), 32).unwrap().0;
    m.place_in(m.robin(), cell, Some(area), 2);
    m.run(145);
    assert!(m.rt.host.dialog_boxes.contains(&0));

    assert_eq!(sys.briefing("SB").unwrap().dialogs[0].speakers, [3, 0, 3, 0, 3, 0, 3, 0]);
    for line in 0..8 {
        let (speaker, text, portrait) = sys.dialog_line("SB", 0, line).expect("dialog line");
        assert_eq!((speaker, portrait), if line % 2 == 1 { ("Robin", 0x102) } else { ("Scarlet", 0x103) });
        assert!(sys.portrait(portrait).is_some() && !text.trim().is_empty(), "line {line}");
        let wav = crate::audio::triggers::resolve_dialog_wav(&sys, "S02_Lei_MP", 0, line).expect("dialog wav");
        let voice = audio.play_dialog_wav(&wav).unwrap().expect("dialog voice started");
        assert!(audio.is_voice_playing(voice), "line {line} ({wav})");
        // Every line is longer than 2.3 s.
        let _ = audio.render_frames(44_100);
        assert!(audio.is_voice_playing(voice), "line {line} ({wav}) ended prematurely");
        audio.stop_voice(voice);
    }
}

/// #174 without a campaign; #229 on BOOM targets (Tac03/Tac21) and a repeated #218 report once and do nothing.
#[test]
fn standalone_hq_limit_and_redundant_mission_calls() {
    let Some(mut m) = mission("Sherwood") else { return };
    assert_eq!(m.call(174, &[]), crate::campaign::MAX_TEAM as i32);
    assert_eq!(m.rt.host.diagnostic_count, 0);
    (m.rt.host.hq.in_hq, m.rt.host.hq.hq_method) = (true, 2);
    assert_eq!(m.call(174, &[]), 2);

    for (name, targets) in [("Tac03_FoC_MP", 0x73..=0x75), ("Tac21_FoB_EC", 0x52..=0x53)] {
        let mut m = mission(name).unwrap();
        m.rt.host.purse = 30;
        for i in targets {
            assert_eq!(m.entity(i).kind, EntityKind::Target);
            for _ in 0..3 {
                m.call(229, &[actor(i)]);
            }
        }
        assert_eq!((m.rt.host.diagnostic_count, m.rt.host.purse, m.rt.host.confiscated_purse), (1, 30, 0));
    }

    let mut m = mission("Emb09_FoB_JMS").unwrap();
    let (chief, man) = (72, 76);
    if !m.entity(chief).subordinates.contains(&man) {
        m.entity_mut(chief).subordinates.push(man);
    }
    let before = m.entity(chief).subordinates.clone();
    for _ in 0..3 {
        m.call(218, &[actor(chief), actor(man)]);
    }
    assert_eq!(m.entity(chief).subordinates, before);
    assert!(m.rt.host.squad_changes.is_empty());
    assert_eq!(m.rt.host.diagnostic_count, 1);
}

/// `GetAttitude` (`0x575f00`, vfunc `+0x130`) is 1 for enemy soldiers and the civilians on the sheriff's side.
#[test]
fn get_attitude_is_the_side() {
    let Some(mut m) = mission("Emb08_FoA_JMS") else { return };
    let collector = m.scene.actors.iter().find(|a| a.sheriff_civilian).expect("tax collector");
    assert_eq!(collector.class_code.as_deref(), Some("CVTC"));
    let entities = m.rt.host.world.entities.clone();
    for (i, e) in entities.iter().enumerate().filter(|(_, e)| e.kind.is_character()) {
        let enemy = e.kind == EntityKind::Soldier && !e.ally || e.sheriff_civilian;
        assert_eq!(m.call(128, &[actor(i)]), i32::from(enemy), "{i} {:?}", e.kind);
    }
    assert_eq!(entities.iter().filter(|e| e.sheriff_civilian).count(), 1);
}

#[test]
fn sheriffs_civilians_act_in_their_missions() {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let gd = game_data!();
    let acts = [sub::CIVILIAN_ENEMY_REACTIONTIME, sub::RUN_TO_DOOR, sub::FLEEING_PANIC, sub::HIDING];
    let names = missions(&gd);
    let next = AtomicUsize::new(0);
    let with_civilians = AtomicUsize::new(0);
    let idle: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(1, usize::from).min(6).min(names.len().max(1));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(name) = names.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let scene = Scene::load(&gd, name).unwrap();
                    let civilians: Vec<usize> = (0..scene.ai.npcs.len())
                        .filter(|i| scene.is_sheriff_civilian(scene.ai.npcs[*i].sprite))
                        .collect();
                    if civilians.is_empty() {
                        continue;
                    }
                    with_civilians.fetch_add(1, Ordering::Relaxed);
                    let mut rt = ScriptRuntime::load(&gd, &scene).unwrap().expect("mission has a script");
                    rt.popup_auto_close = Some(5);
                    let mut m = Run { scene, rt };
                    let mut acted = vec![false; civilians.len()];
                    let mut ever_free = vec![false; civilians.len()];
                    let mut local_idle = Vec::new();
                    for idx in 0..civilians.len() {
                        if acted[idx] {
                            continue;
                        }
                        let c = civilians[idx];
                        let s = m.scene.ai.npcs[c].sprite;
                        for k in 0..900 {
                            m.run(1);
                            for (j, &cj) in civilians.iter().enumerate() {
                                let nj = &m.scene.ai.npcs[cj];
                                ever_free[j] |= !nj.locked && !m.scene.sprites[nj.sprite].hidden;
                                if acts.contains(&nj.sub) {
                                    acted[j] = true;
                                }
                            }
                            if acted[idx] {
                                break;
                            }
                            let n = &m.scene.ai.npcs[c];
                            // Until he has noticed, a hero keeps turning up in front of him.
                            if k % 20 == 0 && !n.locked && n.main == main_state::DEFAULT {
                                show_hero(&mut m, c);
                            }
                        }
                        // Locked, inside, or still a grey silhouette, which sees nobody.
                        let no_chance = !ever_free[idx] || m.scene.is_blipped(s);
                        if !no_chance && !acted[idx] {
                            local_idle.push(format!("{name} {c}"));
                        }
                    }
                    if !local_idle.is_empty() {
                        idle.lock().unwrap().extend(local_idle);
                    }
                }
            });
        }
    });
    assert_eq!(with_civilians.into_inner(), 15);
    let idle = idle.into_inner().unwrap();
    // This man of H07 stands on a wall 150 high: `show_hero` lands on the ground below, outside his view cone.
    assert!(idle.iter().all(|i| i == "H07_Not_MK 11"), "{idle:?}");
}

/// Puts a standing, visible hero 50 px before AI `npc`.
fn show_hero(m: &mut Run, npc: usize) {
    let s = m.scene.ai.npcs[npc].sprite;
    let Some(h) = m.scene.heroes().into_iter().find(|&h| !m.scene.hero_down(h)) else { return };
    let Some(layer) = m.scene.sprites[s].motion.as_deref().map(|m| m.layer) else { return };
    let (p, f) = (m.scene.feet_of(s), m.scene.ai.view(&m.scene, npc).forward());
    let ahead = (p.0 + f.0 * 50.0, p.1 + f.1 * 28.0);
    let Some((area, pos)) = m.scene.nav.as_ref().unwrap().resolve(ahead, Some(layer), 48) else { return };
    m.scene.actions.invulnerable.insert(h);
    // The script's own flag (H07 sets it on Robin) is written back to the AI on every tick.
    if let Some(e) = m.rt.host.world.entities.iter_mut().find(|e| e.sprite == Some(h)) {
        e.invisible = false;
    }
    m.scene.ai.set_invisible(h, false);
    m.scene.set_blipped(s, false);
    // Out of the ambush posture of the forest missions.
    m.scene.sprites[h].anim = STAND;
    m.scene.sprites[h].motion.as_deref_mut().unwrap().anim = STAND;
    m.place_in(h, pos, Some(area), layer);
}

#[test]
fn tax_collector_falls_into_the_pit() {
    for (name, pit) in [("Emb02_FoC_MK", "trou"), ("Emb07_FoB_JMS", "hole"), ("Emb08_FoA_JMS", "trou")] {
        let Some(mut m) = running(name, 50) else { return };
        let e = m.rt.host.world.entities.iter().position(|e| e.sheriff_civilian).expect("tax collector");
        assert!(m.entity(e).money > 0, "{name}");
        m.place(m.sprite(e), m.zone(pit).0, 0);
        m.run(950);
        assert_eq!((m.entity(e).money, m.rt.outcome()), (0, Some(Outcome::Victory)), "{name}");
    }
}

/// Playtest 2026-12-17: H02's hanged man (`TG_Corps`), once taken down (message 100 shows actor 59,
/// laid out with initial action 45), is a body Little John carries home to his mother
/// (`Ramene_Maison`: objective 6). Bodies the level lays out dead start dead [bin: `FUN_00414550`].
#[test]
fn h02_hanged_man_is_carried_home() {
    let Some(mut m) = running("H02_Not_EC", 50) else { return };
    let (h59, h198) = (m.call(3, &[59]), m.call(3, &[198]));
    let body = m.sprite((h59 & 0xffffff) as usize);
    assert!(m.scene.placed_dead(body));
    assert_eq!(m.scene.npc_state(body), Some(crate::actions::NpcState::Dead));
    // The take-down (`TG_Corps.ActivatedByHand` -> StartUp message 100).
    m.call(114, &[h59]);
    m.call(113, &[h198]);
    m.run(5);
    let john = m.scene.heroes().into_iter().find(|&h| m.scene.sprites[h].label.starts_with("LittleJohn")).unwrap();
    m.scene.ai.enabled = false;
    m.scene.order_action(john, crate::actions::Order::Carry, body).expect("Little John lifts the body");
    assert!(m.run_until(600, |m| m.scene.actions.heroes[&john].carrying == Some(body)), "picked up");
    let (home, _) = m.zone("Ramene_Maison");
    assert!(m.scene.order_move(&[john], home, false) >= 1, "can walk while carrying");
    // His mother gives the objective; completing one never given does nothing (`0x5a2df0`).
    m.call(26, &[6, 0]);
    let done = |m: &mut Run| m.rt.host.objectives.iter().any(|o| o.text == 6 && o.done);
    assert!(m.run_until(8000, done), "objective 6 once the body is home");
}

#[test]
fn placed_dead_are_dead_before_startup() {
    let Some(mut m) = mission("H02_Not_EC") else { return };
    let body = m.call(3, &[59]);
    assert_eq!(m.call(87, &[body]), 1, "IsDead during Initialize");
}

#[test]
fn placed_dead_soldiers_neither_score_nor_count_as_spared() {
    let Some(mut m) = running("S03_FoB_MP", 2) else { return };
    let enemies = m.rt.host.world.entities.iter().filter(|e| e.kind == EntityKind::Soldier && !e.ally);
    let alive = enemies.clone().filter(|e| !e.dead).count() as u32;
    assert_eq!(enemies.count() as u32 - alive, 7);
    let stats = m.rt.collect_mission_stats(&m.scene, Outcome::Defeat, false, 0);
    assert_eq!((stats.enemies_killed, stats.mission_score), (0, 0));
    assert_eq!((stats.total_enemies, stats.lives_spared, m.rt.counters.total_enemies), (alive, alive, alive));
}

/// OILE payment lists, SKRO difficulty bytes and the real IsTaken handlers [data].
#[test]
fn h01_h02_beggars_reveal_then_stop() {
    use crate::world::{BEGGAR_PRICE, BeggarEvent};
    let Some(_) = test_game_data() else { return };
    let cases: &[(&str, u8, &[(usize, &[usize])])] = &[
        ("H01_Lin_VL", 1, &[(6, &[12, 11, 10, 9, 13])]),
        ("H02_Not_EC", 1, &[(15, &[9]), (16, &[8]), (17, &[11, 12]), (18, &[4, 7, 5])]),
        ("H02_Not_EC", 0, &[(15, &[9, 10]), (17, &[11, 12, 13])]),
    ];
    for &(mission, difficulty, sellers) in cases {
        let mut m = running(mission, 50).unwrap();
        m.scene.ai.perception = false;
        m.scene.set_difficulty(difficulty);
        m.scene.actions.purse = 1000;
        let h = m.robin();
        for &(actor, slots) in sellers {
            let b = m.scene.world.beggars.beggars.iter().find(|b| b.actor == actor).unwrap().sprite;
            for (k, &slot) in slots.iter().enumerate() {
                m.place_near(h, b, (20.0, 0.0));
                let price_before = m.scene.band_money();
                let sp = m.scene.world.scrolls.scrolls[slot].sprite.unwrap();
                assert!(m.scene.sprites[sp].hidden, "{mission} {slot}");
                // The mission script may mark a listed scroll itself first (H02 `_1_Show_Mend2`, slot 7):
                // that payment then reveals nothing, as in `FUN_00471090`.
                let fresh = m.scene.world.scrolls.can_reveal(&m.scene.mission, difficulty, slot);
                assert_eq!(m.scene.order_beggar_or_scroll(h, b, false), Some(Ok(())), "{mission} {actor} {slot}");
                let BeggarEvent::Paid { revealed, bark, .. } = wait_for_payment(&mut m);
                assert_eq!(m.scene.band_money(), price_before - BEGGAR_PRICE);
                let last = k + 1 == slots.len();
                if !fresh {
                    assert!(revealed.is_empty(), "{mission} {actor} {slot}");
                    assert_eq!(bark, if last { 102 } else { 100 }, "{mission} {actor} {slot}");
                    m.run(40);
                    continue;
                }
                assert_eq!(revealed, [slot], "{mission} {actor}");
                assert_eq!(bark, if last { 101 } else { 99 }, "{mission} {actor} {slot}");
                let clover = mission == "H02_Not_EC" && matches!(slot, 10 | 13);
                let status = if clover { 2 } else { 1 };
                let e = m.rt.host.world.slot_entity(EntityKind::Scroll, slot).unwrap();
                assert_eq!(m.entity(e).scroll_status, status);
                assert!(!m.scene.sprites[sp].hidden, "{mission} {slot}");
                m.run(40);
                if clover {
                    let restored = &mut m.scene;
                    assert_eq!(restored.beggar_cursor(h, b), None);
                    assert_eq!(restored.sprites[sp].kind, crate::scene::SpriteKind::Bonus);
                    let bonus = restored.world.bonuses.bonuses.last().unwrap();
                    assert_eq!((bonus.sprite, bonus.kind), (Some(sp), 10));
                    let before = restored.clovers();
                    assert!(restored.pick_up_bonus(h, bonus.index));
                    assert_eq!(restored.clovers(), before + 1);
                }
            }
            let money = m.scene.band_money();
            assert_eq!(m.scene.beggar_cursor(h, b), None);
            assert!(!m.scene.beggar_for(h, b));
            assert!(m.scene.order_beggar_or_scroll(h, b, false).unwrap().is_err());
            assert!(m.scene.order_context(h, b, false).is_err());
            m.scene.beggar_paid(h, b);
            assert_eq!(m.scene.band_money(), money);
            assert!(m.scene.world.beggars.events.is_empty());
        }
        // H01 BeggarHaldric and H02 Marian_Maison set objectives only upon reading.
        let (slot, objective, popup) = match (mission, difficulty) {
            ("H01_Lin_VL", _) => (10, 4, 7),
            ("H02_Not_EC", 1) => (8, 8, 14),
            _ => continue,
        };
        m.rt.take_ui_events();
        m.scene.world.scrolls.collect_now(h, slot, &mut m.scene.sprites).unwrap();
        m.run(400);
        assert!(m.rt.host.objectives.iter().any(|o| o.text == objective), "{mission}");
        assert!(m.rt.take_ui_events().contains(&UiEvent::Popup { text: popup }), "{mission}");
    }
}


/// Debut's intro (`PostInitialize`): `RecordPlayAnimFreeze` on a `BOOM` target starts the animation and completes
/// the element at once (`0x4bc33f..0x4bc362`), so the script timers alone pace the crash: `chariot05` (68) at 0,
/// `chariot05_b2` (69) 100 ticks later, `_b3` (70) 73 after that, `_b4` (71) at 139. The cart (the horses) is off the
/// map (`RecordDeactivateMobileElement`: `+0x12 = 0` on the cart and its elements, `0x4af1d0`) and does not move
/// (`0x4ab600` tests `+0x12`) until `RecordActiveMobileElement` at 174, then gallops off along its rail [bin].
#[test]
fn embtut_crusher_and_horses_follow_the_script_timers() {
    let Some(mut m) = running("EmbTut_FoC_EC", 1) else { return };
    let cart = m.rt.host.world.slot_entity(EntityKind::Cart, 0).unwrap();
    let parts: Vec<usize> = m.scene.world.carts.carts[0].parts.iter().map(|p| p.sprite).collect();
    let start = m.scene.world.carts.carts[0].pos;
    assert_eq!(m.entity(68).anim.as_ref().map(|a| a.id), Some(160));
    let mut started = [Some(1), None, None, None];
    let mut shown = None;
    for _ in 0..400 {
        m.run(1);
        let t = m.rt.tick;
        for (k, first) in started.iter_mut().enumerate() {
            if first.is_none() && m.entity(68 + k).anim.as_ref().is_some_and(|a| a.id == 160) {
                *first = Some(t);
            }
        }
        let hidden = parts.iter().all(|&s| m.scene.sprites[s].hidden);
        let c = &m.scene.world.carts.carts[0];
        if shown.is_none() && hidden && t >= 170 {
            let crash = m.sprite(69);
            let frame = m.scene.sprite_placement_at(crash, t).unwrap().bank_frame;
            assert_ne!(frame, 1042, "horses vanished before the cart appeared at tick {t}");
        }
        match shown {
            None if hidden => assert_eq!(c.pos, start, "tick {t}: a cart off the map does not move"),
            None => shown = Some(t),
            Some(_) => assert!(hidden == c.off_map() && !m.entity(cart).removed, "tick {t}: on the map to the end of the path"),
        }
    }
    let started = started.map(Option::unwrap);
    let near = |t: u64, want: u64| t.abs_diff(want) <= 3;
    assert!(near(started[0], 1) && near(started[1], 101) && near(started[2], 174) && near(started[3], 140), "{started:?}");
    assert!(shown.is_some_and(|t| near(t, 175)), "{shown:?}");
    let c = &m.scene.world.carts.carts[0];
    assert!(dist(c.pos, start) > 500.0, "the horses gallop away: {:?}", c.pos);
}

/// "A strong man should be able to push them": `rocher_b1` (`BOOM` 8, flags `0x10`) is used by kicking (skill 9,
/// Little John) and its `ActivatedByLever` drops the boulder: `rocher_b2` (13, an unflagged double drawn on the same
/// spot) plays 160, msg 2992 runs `tuage` on sector 46 (`InflictPain(a, 10, 1)`: element 0x26 with 10 HP and 100 KO,
/// `0x57757c..0x5775e3`), msgs 2994 / 2993 open patches 21, 5 and 6. The double has no interaction flags, so it
/// never takes the click (`0x4bb240` asks the flags before the pixel) [bin].
#[test]
fn embtut_little_john_pushes_the_boulder_onto_soldiers() {
    let Some(mut m) = running("EmbTut_FoC_EC", 1100) else { return };
    m.scene.ai.enabled = false;
    let (rock, double) = (m.target("rocher_b1"), m.target("rocher_b2"));
    let sprite = m.scene.world.targets.targets[rock].sprite.unwrap();
    let (x, y, w, h) = crate::scene::sprite_rect_at(&m.scene.sprites[sprite], &m.scene.frame_sizes, m.rt.tick).unwrap();
    let on_rock = (x + w / 2.0, y + h / 2.0);
    assert_eq!(m.scene.target_at_tick(on_rock, m.rt.tick), Some(rock), "the double {double} hides the boulder");
    let john = m.scene.heroes().into_iter().find(|&h| m.scene.sprites[h].label.starts_with("LittleJohn")).unwrap();
    assert_eq!(m.scene.target_interact_kind(m.robin(), rock), None, "Robin is not strong enough");
    assert_eq!(m.scene.target_interact_kind(john, rock), Some(TargetInteractKind::Kick));

    let victim = m.sprite(46);
    let zone = m.rt.host.world.locations[46].clone();
    m.place(victim, (90.0, 510.0), 0);
    assert!(zone.contains((90.0, 510.0)));
    m.place(john, (60.0, 372.0), 1);
    assert!(m.scene.order_interact_target(john, rock, TargetInteractKind::Kick));
    let knocked = |m: &Run| matches!(m.scene.actions.npcs[&victim].state, NpcState::KnockedOut { .. });
    assert!(m.run_until(150, |m| knocked(m)), "the boulder knocks the soldier out");
    assert!(m.scene.sprites[sprite].hidden && !m.entity(67).present());
    assert_eq!(m.entity(72).anim.as_ref().map(|a| a.id), Some(160));
    assert!(m.scene.actions.npcs[&victim].health < 45);
    m.run(100);
    let patch = |m: &Run, i: usize| m.scene.is_patch_active(i) || m.scene.world.patches.patches[i].opening;
    assert!(patch(&m, 21) && patch(&m, 5) && patch(&m, 6));
}

/// `trou01_v2.EnterZone` opens patch 12 and records msg 4003, whose `ejectage` takes every hostile walker still in
/// sector 43 off the map. The covered pit's repulsive point (`SetTrap`: kind 1) is for PCs only (`0x4ecb96..0x4ecbd0`
/// keeps a zone only for the walker's type bit), so a guard on an errand past it walks straight over it [bin]; the
/// open pit (kind 2 | 4) then repels soldiers and civilians. The message leaves in the tick of the entry, before the
/// guard walks on. Playtest: a guard used to set the pit off from its rim and walk on untrapped.
#[test]
fn embtut_pit_swallows_a_guard_walking_over_it() {
    let Some(mut m) = running("EmbTut_FoC_EC", 1100) else { return };
    let pits = |m: &Run| m.scene.repulsive_points.iter().map(|p| p.3).collect::<Vec<_>>();
    assert_eq!(pits(&m), [1, 1, 1]);
    let s = m.sprite(47);
    m.place(s, (400.0, 722.0), 0);
    m.entity_mut(47).pos = (400.0, 722.0);
    assert!(crate::ai::Ai::walk_for_test(&mut m.scene, s, (550.0, 716.0)));
    let zone = m.rt.host.world.locations[43].clone();
    let mut entered = false;
    m.run_until(150, |m| {
        entered |= zone.contains(m.scene.feet_of(s));
        !m.entity(47).present()
    });
    assert!(entered, "the guard walks over the covered pit");
    assert!(!m.entity(47).present() && m.scene.sprites[s].hidden, "the guard falls into the pit");
    assert_eq!(pits(&m), [1, 1, 1, 2 | 4]);
}

/// Each PC owns his walk-and-take elements (`0x4b26a0`): two heroes sent to two scrolls both read theirs, and
/// another hero's order on the way cancels neither [bin].
#[test]
fn embtut_two_heroes_read_their_scrolls() {
    let Some(mut m) = running("EmbTut_FoC_EC", 600) else { return };
    m.scene.ai.enabled = false;
    m.rt.take_ui_events();
    let heroes = m.scene.heroes();
    let (a, b, c) = (heroes[1], heroes[2], heroes[3]);
    let (trous, merry) = (2, 3);
    assert!(m.scene.order_collect_scroll(a, trous) && m.scene.order_collect_scroll(b, merry));
    m.run(10);
    assert_eq!(m.scene.order_move(&[c], m.scene.feet_of(a), false), 1);
    let mut texts = BTreeSet::new();
    m.run_until(1500, |m| {
        texts.extend(m.rt.take_ui_events().into_iter().filter_map(|e| match e {
            UiEvent::Popup { text } => Some(text),
            _ => None,
        }));
        texts.len() == 2
    });
    assert_eq!(texts, BTreeSet::from([3, 4]));
}

/// The covered pits' points (`SetTrap`: kind 1, radius 30) are the PCs' zones: every walker's anticollision
/// (`0x561040`, the zones from `0x4ecb50` by element type) steers a hero around one, and an order into one ends at
/// its rim (the blocked walk is dropped, `0x563e90`) [bin].
#[test]
fn embtut_heroes_keep_out_of_the_covered_pits() {
    let Some(mut m) = running("EmbTut_FoC_EC", 1100) else { return };
    m.scene.ai.enabled = false;
    let (pit, radius) = (m.scene.repulsive_points[0].0, m.scene.repulsive_points[0].1);
    assert_eq!((pit, radius, m.scene.repulsive_points[0].3), ((470.0, 715.0), 30.0, 1));
    let robin = m.robin();
    let gap = |m: &Run| { let p = m.scene.feet_of(robin); (p.0 - pit.0).hypot(p.1 - pit.1) };
    for (to, end) in [((550.0, 716.0), (550.0, 716.0)), (pit, (440.0, 718.0))] {
        m.place(robin, (400.0, 722.0), 0);
        assert_eq!(m.scene.order_move(&[robin], to, false), 1);
        let mut closest = f32::MAX;
        m.run_until(200, |m| {
            closest = closest.min(gap(m));
            !m.moving(robin)
        });
        assert!(!m.moving(robin), "{to:?}: the walk ends");
        assert!(closest >= radius, "{to:?}: Robin keeps out of the pit ({closest})");
        let at = m.scene.feet_of(robin);
        assert!(dist(at, end) < 24.0, "{to:?}: Robin ends at {at:?}");
    }
}

/// The action cursor takes a target only for the one selected PC who can use it (`0x4bb240` pick mode 3: the
/// selected PC's `0x4baeb0` mask before the pixel, no PC unless exactly one is selected) [bin]: Little John's kick
/// target `rocher_b1` (flags `0x10`) is ground for Robin, or for both selected, so a click there walks.
#[test]
fn embtut_boulder_is_pickable_only_for_little_john() {
    let Some(m) = running("EmbTut_FoC_EC", 1100) else { return };
    let Some(gd) = test_game_data() else { return };
    let sys = crate::text::TextSystem::load(&gd).unwrap();
    let hud = crate::ui::Hud::new(&gd, &sys, &m.scene).unwrap();
    let rock = m.target("rocher_b1");
    let sprite = m.scene.world.targets.targets[rock].sprite.unwrap();
    let (x, y, w, h) = crate::scene::sprite_rect_at(&m.scene.sprites[sprite], &m.scene.frame_sizes, m.rt.tick).unwrap();
    let on_rock = (x + w / 2.0, y + h / 2.0);
    let robin = m.robin();
    let john = m.scene.heroes().into_iter().find(|&h| m.scene.sprites[h].label.starts_with("LittleJohn")).unwrap();
    assert_eq!(m.scene.target_action_mask(robin) & crate::world::TARGET_FLAG_KICK, 0);
    assert_eq!(m.scene.action_target_at(&[john], on_rock, m.rt.tick), Some(rock));
    assert_eq!(m.scene.action_target_at(&[robin], on_rock, m.rt.tick), None, "Robin cannot kick");
    assert_eq!(m.scene.action_target_at(&[john, robin], on_rock, m.rt.tick), None, "two PCs selected");
    let cursor = |sel: &[usize]| crate::game::context_cursor(&m.scene, &hud, sel, None, on_rock, m.rt.tick);
    // Little John is a named hero (PC `vfunc+0xf8` = profile `+0x35`), so his kick cursor is the fist `0xb6`.
    assert_eq!(cursor(&[john]), crate::ui::CursorKind::TargetPush);
    for sel in [&[robin][..], &[robin, john]] {
        assert!(!matches!(cursor(sel), crate::ui::CursorKind::TargetPush | crate::ui::CursorKind::Cancel), "{sel:?}");
    }
}

/// `SetActorLocation(a, NULL)` (`0x5718d0`) on an NPC whose AI is not locked runs `LockAI(a, false)` (`0x418b80`),
/// which aborts his current order (`0x46bcb0(8)`): a scripted walk ends where he was taken off. Under `LockAI` the
/// order goes on unseen (the mover only skips the anticollision while `+0x12` is clear, `0x5b8af3`) [bin].
#[test]
fn removing_an_npc_ends_his_walk_unless_his_ai_is_locked() {
    let Some(mut m) = running("H02_Not_EC", 1) else { return };
    m.scene.ai.enabled = false;
    let e = 60;
    let s = m.sprite(e);
    assert!(m.entity(e).kind.is_npc() && m.entity(e).present() && !m.entity(e).ai_locked);
    let from = m.scene.feet_of(s);
    let to = m.rt.host.world.temp_location((from.0 + 150.0, from.1), m.entity(e).layer) as u32;
    let back = m.rt.host.world.temp_location(from, m.entity(e).layer) as i32;
    // Not locked, then locked: SetActorLocation(NULL) locked his AI the first time, and a new location keeps it.
    for locked in [false, true] {
        m.sequence(vec![RecordedAction::Move { actor: handle(tag::ACTOR, e), location: to, style: 0 }]);
        m.run(6);
        assert!(m.entity(e).moving.is_some() && dist(m.scene.feet_of(s), from) > 8.0, "{locked}: he walks");
        m.call(96, &[actor(e), 0]);
        m.run(1);
        let (en, at) = (m.entity(e), m.scene.feet_of(s));
        assert!(en.removed && en.ai_locked && m.scene.sprites[s].hidden, "{locked}: off the map, AI locked");
        m.run(10);
        let moved = dist(m.scene.feet_of(s), at);
        if locked {
            assert!(m.entity(e).moving.is_some() && moved > 10.0, "LockAI keeps the walk ({moved})");
        } else {
            assert!(m.entity(e).moving.is_none() && !m.moving(s) && moved < 1.0, "walk aborted ({moved})");
            m.call(96, &[actor(e), back]);
            m.run(1);
            assert!(m.entity(e).present() && m.entity(e).ai_locked && dist(m.scene.feet_of(s), from) < 1.0);
        }
    }
}

/// `SetActorLocation(a, point)` (`0x5718d0`) only moves the mover (`0x464530`) and sets the location's layer and
/// area (`+0xde`, `+0xe0`); the order stays (`0x5719cd..0x571a2d`) [bin]. A sequence's walk and a player's walk both
/// go on from the new spot to their goal, without snapping back, and the sequence still waits for the arrival.
#[test]
fn placing_a_walker_keeps_his_walk_from_the_new_spot() {
    let Some(mut m) = running("H02_Not_EC", 1) else { return };
    m.scene.ai.enabled = false;
    let e = 60;
    let s = m.sprite(e);
    let layer = m.entity(e).layer;
    let from = m.scene.feet_of(s);
    let goal = (from.0 + 150.0, from.1);
    let to = m.rt.host.world.temp_location(goal, layer) as u32;
    let back = m.rt.host.world.temp_location(from, layer) as i32;
    m.call(134, &[actor(e), 0]);
    m.sequence(vec![RecordedAction::Move { actor: handle(tag::ACTOR, e), location: to, style: 0 }]);
    m.run(12);
    let away = m.scene.feet_of(s);
    assert!(m.entity(e).moving.is_some() && dist(away, from) > 20.0, "he walks ({away:?})");
    assert_eq!(m.call(96, &[actor(e), back]), 1);
    m.run(2);
    let at = m.scene.feet_of(s);
    assert!(dist(at, from) < 12.0, "placed back at the start, no snap back ({at:?}, was {away:?})");
    assert!(m.entity(e).moving.is_some() && m.moving(s), "the sequence's walk goes on");
    assert!(m.run_until(200, |m| m.entity(e).moving.is_none()), "he arrives");
    let end = m.scene.feet_of(s);
    assert!(dist(end, goal) < 8.0 && dist(m.entity(e).pos, end) < 1.0, "at the goal ({end:?})");

    // A PC's own walk, ordered by the player.
    let robin = m.robin();
    let re = m.rt.host.world.entity_of_sprite(robin).unwrap();
    m.place(robin, from, layer);
    assert_eq!(m.scene.order_move(&[robin], goal, false), 1);
    let target = m.scene.sprites[robin].motion.as_deref().unwrap().path.last().unwrap().pos;
    m.run(12);
    assert!(dist(m.scene.feet_of(robin), from) > 20.0);
    assert_eq!(m.call(96, &[actor(re), back]), 1);
    m.run(2);
    assert!(dist(m.scene.feet_of(robin), from) < 12.0 && m.moving(robin), "Robin walks on from the new spot");
    assert!(m.run_until(200, |m| !m.moving(robin)));
    assert!(dist(m.scene.feet_of(robin), target) < 1.0, "Robin reaches his goal");
}

/// Carts keep their mover at `+0x50` as well (`0x4ab6aa`): `SetActorLocation` moves the cart, which rolls on from
/// there to its next RAIL point (`0x4ab600`) [bin]. EmbTut's horses gallop off at tick 174.
#[test]
fn placing_a_cart_moves_it_and_it_rolls_on() {
    let Some(mut m) = running("EmbTut_FoC_EC", 190) else { return };
    let e = m.rt.host.world.entities.iter().position(|e| e.kind == EntityKind::Cart).unwrap();
    let slot = m.entity(e).slot;
    let cart = |m: &Run| m.scene.world.carts.carts[slot].clone();
    let c = cart(&m);
    assert!(c.active && c.speed > 0.0 && c.next_wp < c.waypoints.len(), "the cart rolls");
    let wp = c.waypoints[c.next_wp].pos;
    let spot = (c.pos.0 + 0.5 * (wp.0 - c.pos.0), c.pos.1 + 0.5 * (wp.1 - c.pos.1) + 30.0);
    let at = m.rt.host.world.temp_location(spot, m.entity(e).layer) as i32;
    assert_eq!(m.call(96, &[actor(e), at]), 1);
    m.run(1);
    let c = cart(&m);
    assert!(dist(c.pos, spot) <= c.speed + 0.5, "moved to the location ({:?})", c.pos);
    let sp = &m.scene.sprites[c.parts[0].sprite];
    assert_eq!(sp.pos, (c.pos.0.round() as i32, c.pos.1.round() as i32), "its parts follow");
    m.run(3);
    assert!(dist(cart(&m).pos, spot) > c.speed, "and rolls on");
    assert!(dist(m.entity(e).pos, cart(&m).pos) <= cart(&m).speed + 0.5);
}

/// S01 "First Companions" by day and H02 by night use the same two overlapping
/// PPPP landings. StartUp locks the route through gate 76 (S01 #186, #187).
#[test]
fn nottingham_castle_ledge_has_a_boost_and_an_unlock_detour() {
    use crate::game::{MovePick, movement_pick};
    for name in ["S01_Not_VL", "H02_Not_EC"] {
        let Some(mut m) = running(name, 20) else { return };
        let robin = m.robin();
        m.place(robin, (671., 1520.), 2);
        let s = &mut m.scene;
        let n = s.nav.as_ref().unwrap();
        let (foot, ledge, wall) = (n.flat[88].unwrap(), n.flat[107].unwrap(), n.flat[104].unwrap());
        let goal = (669., 1390.);
        assert_eq!(s.sprites[robin].motion.as_ref().unwrap().area, Some(foot));
        assert_eq!(movement_pick(s, &[robin], (655., 1398.)), MovePick::Landing((ledge, goal, true)));
        assert!(!s.can_walk_to(robin, ledge, goal));
        let boosted = n.find_path_caps(foot, (671., 1520.), ledge, goal, s.caps_of(robin).with_legup(true)).unwrap();
        let links: Vec<_> = boosted.iter().filter_map(|p| p.link).collect();
        assert_eq!(links.len(), 1);
        assert_eq!(n.links[links[0]].legup, [false, true]);
        if name == "S01_Not_VL" {
            assert!(s.heroes().iter().all(|&h| !s.sprites[h].label.starts_with("LittleJohn")));
            assert!(!n.is_link_open(n.door_links[76].unwrap(), Caps::ALL.user));
        }

        // UNLOCK opens the portcullis. It must not grant the leg-up ability.
        s.world.patches.unlock_all(s.nav.as_mut());
        s.ai.enabled = false;
        assert_eq!(s.order_move_into(&[robin], ledge, goal, false), 1);
        let n = s.nav.as_ref().unwrap();
        let path = &s.sprites[robin].motion.as_ref().unwrap().path;
        let mut steps = path.iter().filter_map(|p| p.link);
        assert!(steps.clone().any(|li| matches!(n.door_of_link(li), Some(65..=67))));
        assert!(!steps.clone().any(|li| li == links[0]));
        let last = &n.links[steps.next_back().unwrap()];
        assert_eq!((last.b.area, last.a.area), (wall, ledge));
        for t in 21..=3020 {
            s.step(t);
            if !s.sprites[robin].motion.as_ref().unwrap().is_moving() {
                break;
            }
        }
        let mover = s.sprites[robin].motion.as_ref().unwrap();
        assert_eq!(mover.area, Some(ledge), "{name} stopped at {:?}", mover.pos);
    }
}

/// H07 `InitializePCs`: `SetPosture(Robin, 100)` puts the contest archer in posture 0x17 (`0x5765ec`): nobody sees
/// him (`FUN_00489680`), his bow refuses soldiers with bark E14 (`0x4df183`), the contest target is still fair game,
/// and a walk ends the posture.
#[test]
fn h07_contest_posture_hides_robin_and_keeps_his_bow_on_the_targets() {
    let Some(mut m) = mission("H07_Not_MK") else { return };
    let robin_entity = m.rt.host.world.pcs[0];
    let robin = m.sprite(robin_entity);
    assert!(m.run_until(800, |m| m.startup_var(2) == 1 && !m.rt.host.user_locked), "the intro ends");
    assert_eq!(m.entity(robin_entity).posture, 100);
    assert!(m.scene.contest_posture(robin));
    let soldier = m.scene.actions.npcs.keys().copied().find(|&v| {
        m.scene.is_hostile_npc(v) && !m.scene.actions.npcs[&v].armoured && !m.scene.sprites[v].hidden
    });
    let soldier = soldier.expect("a soldier in H07");
    assert_eq!(m.scene.can_order(robin, crate::actions::Order::Shoot, soldier), Err("not during the contest"));
    let target = m.target("Target_concours_01");
    let target_sprite = m.scene.world.targets.targets[target].sprite.unwrap();
    m.scene.order_shoot_target(robin, target_sprite).expect("shoot the contest target");
    m.run_until(60, |_| false);
    assert!(m.scene.contest_posture(robin), "the bow keeps posture 0x17");
    let at = m.scene.feet_of(robin);
    m.scene.order_move(&[robin], (at.0 + 60.0, at.1), false);
    m.run_until(10, |_| false);
    assert!(!m.scene.contest_posture(robin), "a walk ends it");
}

/// #25 `ForceEmergencyBox` (`0x578c70` → `0x57ff70`) takes an unnamed sector off the zone tracker, so its member
/// list (#204, #205) keeps whoever was inside; #153 (`0x57fdb0`) still takes a member out. A named sector is
/// refused [bin].
#[test]
fn force_emergency_box_freezes_a_sector_and_remove_actor_still_works() {
    let Some(mut m) = running("H02_Not_EC", 5) else { return };
    let w = &m.rt.host.world;
    let sector = |named: bool| {
        w.locations.iter().position(|l| matches!(&l.kind, LocationKind::Sector { name, .. } if name.is_some() == named))
    };
    let (Some(zone), Some(named)) = (sector(false), sector(true)) else { panic!("H02 has both kinds of sector") };
    let LocationKind::Sector { poly, .. } = &w.locations[zone].kind else { unreachable!() };
    let (x0, x1) = (poly.iter().map(|p| p.0).min().unwrap(), poly.iter().map(|p| p.0).max().unwrap());
    let (y0, y1) = (poly.iter().map(|p| p.1).min().unwrap(), poly.iter().map(|p| p.1).max().unwrap());
    let inside = (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (f32::from(x), f32::from(y))))
        .find(|&p| w.locations[zone].contains(p))
        .expect("a point in the sector");
    let pc = w.pcs[0];
    let z = handle(tag::LOCATION, zone) as i32;
    m.entity_mut(pc).pos = inside;
    let count = m.call(204, &[z]);
    assert!(count >= 1);

    m.call(25, &[z, 3]);
    m.entity_mut(pc).pos = (-1000.0, -1000.0);
    assert_eq!(m.call(204, &[z]), count, "the member list is frozen");
    assert_eq!(m.call(153, &[actor(pc), z]), 1);
    assert_eq!(m.call(204, &[z]), count - 1, "#153 takes him out");
    assert_eq!(m.call(153, &[actor(pc), z]), 0, "he is no longer inside");

    let before = m.rt.host.frozen_zones.len();
    m.call(25, &[handle(tag::LOCATION, named) as i32, 3]);
    assert_eq!(m.rt.host.frozen_zones.len(), before, "a named sector is not a motion area");
    assert!(m.has_diagnostic("not a motion area"));
}

/// A cancelled step takes the later levels of its sequence with it, whoever they are for; the rest of its level
/// goes on (`FUN_00585320`). A step for the same actor in another sequence cancels it (`FUN_0046ad00`).
#[test]
fn a_replaced_step_ends_its_sequence() {
    let Some(mut m) = running("H02_Not_EC", 60) else { return };
    m.rt.player.running.clear();
    let pcs = m.rt.host.world.pcs.clone();
    let (a, b) = (actor(pcs[0]) as u32, actor(pcs[1]) as u32);
    let step = |level, action| SequenceStep { level, action };
    let turn = |actor, arg| RecordedAction::Action { actor, action: 1, arg };
    let d = |m: &Run| (m.entity(pcs[0]).dir, m.entity(pcs[1]).dir);
    let set = |m: &mut Run| (m.entity_mut(pcs[0]).dir, m.entity_mut(pcs[1]).dir) = (0, 0);
    let looping = || Sequence {
        steps: vec![
            step(0, RecordedAction::PlayAnimLoop { actor: a, anim_id: 3 }),
            step(0, RecordedAction::Timer { ticks: 10 }),
            step(1, turn(b, 5)),
        ],
    };
    // A loop never ends by itself (`0x466dd7`).
    set(&mut m);
    m.rt.host.new_sequences.push(looping());
    m.run(40);
    assert_eq!((m.rt.player.running.len(), d(&m).1), (1, 0));
    m.sequence(vec![turn(a, 7)]);
    m.run(2);
    assert_eq!((m.rt.player.running.len(), d(&m)), (0, (7, 0)));
    // `StopActor`: the timer beside it still runs out, then nothing follows.
    m.rt.host.new_sequences.push(looping());
    m.run(3);
    m.call(103, &[a as i32]);
    m.run(2);
    assert_eq!(m.rt.player.running.len(), 1);
    m.run(12);
    assert_eq!((m.rt.player.running.len(), d(&m).1), (0, 0));
    // A step for a knocked out man never ends either.
    let man = m.rt.host.world.entities.iter().position(|e| e.kind == EntityKind::Soldier && e.present()).unwrap();
    m.knock_out(m.sprite(man));
    assert!(m.run_until(50, |m| m.entity(man).ko));
    m.rt.player.running.clear();
    m.sequence(vec![RecordedAction::PlayAnim { actor: actor(man) as u32, anim_id: 3 }, turn(b, 5)]);
    m.run(2);
    assert_eq!((m.rt.player.running.len(), d(&m).1), (0, 0));
}

/// `RecordTurnTo` turns a sixteenth per tick (`0x55f0f0`) and `RecordSpeak` does not hold its sequence (`0x48da80`).
#[test]
fn turning_takes_time_and_speech_does_not() {
    let Some(mut m) = running("H02_Not_EC", 60) else { return };
    m.rt.player.running.clear();
    let pc = m.rt.host.world.pcs[0];
    let other = m.rt.host.world.pcs[1];
    let a = actor(pc) as u32;
    let place = m.rt.host.world.locations.iter().position(|l| !l.is_sector()).unwrap();
    let to = m.rt.host.world.locations[place].pos;
    let from = m.entity(pc).pos;
    let want = crate::anim::dir_from_vector(to.0 - from.0, to.1 - from.1);
    let s = m.sprite(pc);
    m.scene.sprites[s].motion.as_deref_mut().unwrap().dir = (want + 6) & 15;
    m.sequence(vec![
        RecordedAction::TurnTo { actor: a, location: handle(tag::LOCATION, place) },
        RecordedAction::SpeakPC { pc: a, text_id: 0, arg: 0 },
        RecordedAction::Action { actor: actor(other) as u32, action: 1, arg: 9 },
    ]);
    m.entity_mut(other).dir = 0;
    m.run(3);
    assert_eq!((m.entity(pc).dir, m.entity(other).dir), ((want + 3) & 15, 0));
    m.run(5);
    assert_eq!((m.entity(pc).dir, m.entity(other).dir), (want, 9));
}

/// `RecordEnterGame` puts the actor outside the map and walks him straight in (`0x577650`).
#[test]
fn enter_game_walks_in_from_the_map_edge() {
    let Some(mut m) = running("H02_Not_EC", 60) else { return };
    m.rt.player.running.clear();
    let pc = m.rt.host.world.pcs[0];
    let to = m.entity(pc).pos;
    m.rt.host.world.temps.push((to, 0));
    let location = handle(tag::TEMP_LOCATION, m.rt.host.world.temps.len() - 1);
    m.sequence(vec![
        RecordedAction::EnterGame { actor: actor(pc) as u32, location, dir: 4, style: 1 },
        RecordedAction::Timer { ticks: 1000 },
    ]);
    m.run(1);
    let start = m.entity(pc).pos;
    assert!(start.0 < -40.0 && (start.1 - to.1).abs() < 1.0, "{start:?} -> {to:?}");
    let ticks = ((to.0 - start.0) / 7.0) as u64;
    m.run(ticks / 2);
    assert_eq!(m.rt.player.running[0].level, Some(0));
    assert!(m.entity(pc).pos.0 < to.0 - 20.0);
    m.run(ticks / 2 + 10);
    assert_eq!((m.rt.player.running[0].level, m.entity(pc).pos), (Some(1), to));
}

/// The scroll speeds up along the table of `0x4bef7c`; a new camera step ends the one before it.
#[test]
fn camera_scrolls_accelerate_and_replace_each_other() {
    let ramp: Vec<f32> = (0..32).map(crate::script::host::scroll_ramp).collect();
    assert_eq!((ramp[0], ramp[1], ramp[31]), (0.0, 6.0, 32.0));
    assert!(ramp.windows(2).all(|w| w[0] <= w[1]) && ramp.iter().all(|v| v % 2.0 == 0.0), "{ramp:?}");
    let Some(mut m) = running("H02_Not_EC", 60) else { return };
    m.rt.player.running.clear();
    let at = |m: &mut Run, p| {
        m.rt.host.world.temps.push((p, 0));
        handle(tag::TEMP_LOCATION, m.rt.host.world.temps.len() - 1)
    };
    let (far, up) = (at(&mut m, (1000.0, 0.0)), at(&mut m, (0.0, 500.0)));
    m.rt.host.camera_to((0.0, 0.0), None);
    m.sequence(vec![RecordedAction::ScrollCameraTo { location: far }, RecordedAction::Timer { ticks: 500 }]);
    m.run(3);
    assert_eq!(m.rt.camera_focus(), Some((14.0, 0.0)), "2 + 6 + 6");
    m.sequence(vec![RecordedAction::MoveCameraTo { location: up, speed: 3 }]);
    m.run(2);
    assert_eq!(m.rt.player.running[0].level, Some(1), "the first scroll is over");
    let p = m.rt.camera_focus().unwrap();
    assert!((p.0 - 14.0).hypot(p.1) > 5.9 && (p.0 - 14.0).hypot(p.1) < 6.1, "3 px per tick: {p:?}");
}

/// `0x4ce79e..0x4ce8bf`: a zoom step holds its sequence for 8 ticks per level.
#[test]
fn a_zoom_step_ends_when_the_zoom_is_reached() {
    let Some(mut m) = running("H02_Not_EC", 60) else { return };
    m.rt.player.running.clear();
    m.rt.host.camera.zoom = None;
    let mut ticks = |zoom: f32| {
        m.sequence(vec![RecordedAction::SetZoom { zoom }, RecordedAction::Timer { ticks: 500 }]);
        let n = (1..100).find(|_| {
            m.run(1);
            m.rt.player.running.last().unwrap().level == Some(1)
        });
        m.rt.player.running.clear();
        (n.unwrap() - 1, m.rt.host.camera.zoom)
    };
    assert_eq!(ticks(1.0), (0, Some(1.0)));
    assert_eq!(ticks(0.5), (8, Some(0.5)));
    assert_eq!(ticks(2.0), (16, Some(2.0)));
    assert_eq!(ticks(1.5), (0, Some(2.0)), "not a level");
}

/// `RecordMove` spreads over a level per leg (`0x582640`, `0x57431b`): a step recorded with it starts with the last leg.
#[test]
fn a_step_beside_a_move_waits_for_its_last_leg() {
    let Some(mut m) = running("H03_Der_MK", 60) else { return };
    m.rt.player.running.clear();
    m.scene.ai.enabled = false;
    let robin = m.robin();
    let e = m.rt.host.world.entity_of_sprite(robin).unwrap();
    let mover = |m: &Run| m.scene.sprites[robin].motion.as_deref().unwrap().clone();
    let from = mover(&m);
    let nav = m.scene.nav.as_ref().unwrap();
    let route = |to| nav.find_path_caps(from.area.unwrap(), from.pos, nav.resolve(to, None, 32)?.0, to, m.scene.caps_of(robin));
    let ends = nav.links.iter().map(|l| l.a.pos).collect::<Vec<_>>();
    let pick = |crossing: bool| {
        let fits = |&&p: &&(f32, f32)| {
            dist(p, from.pos) > 60.0 && route(p).is_some_and(|r| r.iter().any(|q| q.link.is_some()) == crossing)
        };
        *ends.iter().filter(fits).min_by(|&&a, &&b| dist(a, from.pos).total_cmp(&dist(b, from.pos))).unwrap()
    };
    for (to, crossing) in [(pick(false), false), (pick(true), true)] {
        m.rt.host.camera.zoom = None;
        let location = m.rt.host.world.temp_location(to, 0) as u32;
        let steps = [RecordedAction::Move { actor: handle(tag::ACTOR, e), location, style: 1 }, RecordedAction::SetZoom { zoom: 0.5 }];
        let steps = steps.into_iter().map(|action| SequenceStep { level: 0, action }).collect();
        m.rt.host.new_sequences.push(Sequence { steps });
        m.run(3);
        assert_eq!(m.rt.host.camera.zoom.is_none(), crossing);
        assert!(m.run_until(3000, |m| m.rt.host.camera.zoom.is_some()));
        let r = mover(&m);
        assert!(r.climb.transit.is_none() && r.path[r.next..].iter().all(|p| p.link.is_none()));
        assert!(m.entity(e).moving.is_some(), "on the last leg");
        assert!(m.run_until(3000, |m| m.rt.player.running.is_empty()));
    }
}

/// Every shipped intro unlocks the input it locks by its own `RecordUnLockUser`, and later locks end too.
#[test]
fn every_mission_gives_the_input_back() {
    let gd = game_data!();
    let names = missions(&gd);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let locking = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                while let Some(name) = names.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let mut m = Run::load(&gd, name);
                    let (mut locks, mut since, mut idle) = (0, 0, 0);
                    m.run_until(25 * 200, |m| {
                        let on = m.rt.host.user_locked;
                        locks += usize::from(on && since == 0);
                        since = if on { since + 1 } else { 0 };
                        idle = idle.max(m.rt.host.lock_idle);
                        locks > 0 && !on && m.rt.tick > 200
                    });
                    eprintln!("{name}: {locks} locks, {idle} idle ticks, tick {}", m.rt.tick);
                    assert!(!m.rt.host.user_locked, "{name}: locked for {since} ticks");
                    assert!(!m.has_diagnostic("without RecordUnLockUser"), "{name}");
                    locking.fetch_add(locks.min(1), std::sync::atomic::Ordering::Relaxed);
                }
            });
        }
    });
    assert!(locking.into_inner() > 25);
}

/// Whatever takes the unlock step away gives the input back **[eng]**.
#[test]
fn a_lost_unlock_step_gives_the_input_back() {
    use RecordedAction as A;
    let Some(mut m) = running("H02_Not_EC", 60) else { return };
    m.rt.player.running.clear();
    let pcs = m.rt.host.world.pcs.clone();
    let a = actor(pcs[0]) as u32;
    let locked = |m: &Run| m.rt.host.user_locked;
    let show = |m: &mut Run| {
        m.rt.host.user_locked = false;
        m.sequence(vec![A::LockUser {}, A::PlayAnimLoop { actor: a, anim_id: 3 }, A::UnlockUser {}]);
        m.run(3);
        assert!(locked(m));
    };
    // The unlock runs: the sequence ends.
    m.sequence(vec![A::LockUser {}, A::Timer { ticks: 20 }, A::UnlockUser {}]);
    m.run(10);
    assert!(locked(&m));
    m.run(20);
    assert!(!locked(&m));
    // Another order for the actor cancels the later levels.
    show(&mut m);
    m.call(103, &[a as i32]);
    m.run(2);
    assert!(!locked(&m));
    // The step never ends; a save in between does not start the time again.
    show(&mut m);
    m.run(100);
    let idle = m.rt.host.lock_idle;
    let mut w = crate::save::codec::BinWriter::default();
    crate::save::codec::Part::save(&m.rt.host, &mut w);
    m.rt.host.lock_idle = 0;
    let bytes = w.into_bytes();
    crate::save::codec::Part::load(&mut m.rt.host, &mut crate::save::codec::BinReader::new(&bytes)).unwrap();
    assert!(idle >= 100 && m.rt.host.lock_idle == idle && locked(&m));
    m.run(u64::from(super::player::LOCK_LIMIT) - 90);
    assert!(!locked(&m));
    // The actor dies.
    show(&mut m);
    let e = m.entity_mut(pcs[0]);
    (e.dead, e.ko) = (true, true);
    m.rt.player.tick(&mut m.rt.host, &m.scene);
    assert!(!locked(&m));
}

/// EnterZone and ExitZone need a walk across the zone's outline on its layer (`0x46c8f0`); a character set down
/// by `SetActorLocation` (`0x5718d0`) fires nothing.
#[test]
fn zone_events_need_a_walk_across_the_outline() {
    let Some(mut m) = running("EmbTut_FoC_EC", 5) else { return };
    let pc = m.rt.host.world.pcs[0];
    let z = m.rt.zones.iter().position(|&(l, _)| m.rt.host.world.locations[l].is_sector()).unwrap();
    let zone = m.rt.host.world.locations[m.rt.zones[z].0].clone();
    let (inside, layer) = m.zone(zone.name().unwrap());
    let out = (1..400).map(|k| (inside.0 + 4.0 * k as f32, inside.1)).find(|&p| !zone.contains(p)).unwrap();
    let last = (out.0 - 4.0, out.1);
    let mut put = |p: Point, layer: u16, placed: bool| {
        let e = m.entity_mut(pc);
        (e.pos, e.layer, e.area_building) = (p, layer, None);
        if placed {
            m.rt.host.placed.push(pc);
        }
        m.rt.update_zones(true);
        m.rt.occupancy[z].contains(&pc)
    };
    put(out, layer, true);
    assert!(!put(last, layer, true), "set down inside");
    put(out, layer, true);
    assert!(put(last, layer, false), "walks in");
    assert!(!put(out, layer, false), "walks out");
    assert!(!put(last, layer + 1, false), "another layer");
}

/// H10: a hero stopped by `ZoneOnlyRobin02` in the doorway of the great hall is walked out once, and the player gets
/// him back; the walk used to start with a step off the walk areas, back over the zone's edge, for ever.
#[test]
fn h10_hall_door_sends_a_hero_out_once() {
    let Some(mut m) = running("H10_Yor_VL", 200) else { return };
    assert!(m.run_until(400, |m| !m.rt.host.user_locked));
    let picks = |&h: &usize| m.scene.door_user_of(h) == crate::nav::DoorUser::Pc { pick: true };
    let h = m.scene.heroes().into_iter().find(picks).expect("a hero who opens locks");
    m.place(h, (2511.0, 593.0), 4);
    assert_eq!(m.scene.order_through_door(&[h], 15, false), 1);
    assert!(m.run_until(200, |m| m.rt.host.user_locked), "warned in the door");
    assert!(m.run_until(400, |m| !m.rt.host.user_locked), "free again");
    m.run(100);
    assert!(!m.rt.host.user_locked);
    assert!(dist(m.scene.feet_of(h), (2511.0, 593.0)) < 5.0, "outside at {:?}", m.scene.feet_of(h));
}

/// Playtest: after the confession Robin stayed in the church, and Marian had come in twice. She comes
/// once, from where a way leads there, and Robin steps out when she has gone.
#[test]
fn the_confession_scene_lets_robin_out() {
    let Some(mut m) = running("H02_Not_EC", 60) else { return };
    let who = |m: &Run, n: &str| m.scene.sprites.iter().position(|s| s.label.trim().starts_with(n)).unwrap();
    let (robin, marian) = (who(&m, "RobinHood"), who(&m, "LadyMarian"));
    m.scene.activate_patch(0, 60);
    m.place(robin, (2090.0, 985.0), 0);
    let (mut entered, mut was_in, mut robin_in) = (0, false, false);
    for t in 0..700 {
        if t < 60 {
            m.rt.host.globals[1] = 1;
        }
        if t == 30 {
            m.scene.order_move(&[robin], (2150.0, 965.0), false);
        }
        m.tick();
        let church = m.scene.nav.as_ref().unwrap().locate((2150.0, 967.0), Some(0));
        let inside = !m.scene.sprites[marian].hidden && m.scene.sprites[marian].motion.as_deref().unwrap().area == church;
        entered += usize::from(inside && !was_in);
        was_in = inside;
        robin_in |= m.scene.sprites[robin].hidden;
    }
    assert!(robin_in, "the scene did not start");
    assert_eq!(entered, 1);
    assert!(!m.scene.sprites[robin].hidden);
    let p = m.scene.feet_of(robin);
    assert!((p.0 - 2150.0).hypot(p.1 - 967.0) < 30.0, "{p:?}");
}

#[test]
fn s03_speak_to_peter_then_report_back_to_his_mother() {
    let Some(mut m) = running("S03_FoB_MP", 5) else { return };
    let robin = m.robin();
    for actor in [30, 28, 30] {
        let npc = m.sprite(actor);
        m.place_near(robin, npc, (15.0, 0.0));
        m.scene.order_take_npc_scroll(robin, npc).unwrap();
        m.run(25);
    }
    for text in [4, 5] {
        assert!(m.rt.host.objectives.iter().any(|o| o.text == text && o.done));
    }
}
