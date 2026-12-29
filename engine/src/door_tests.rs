//! Door locks per character, lock picking and guards inside houses (Game.exe `0x51abe0`, element 10,
//! `0x43afc0`, `0x41b5c0`).

use crate::ai::{Role, main_state, sub};
use crate::gamedata::test_game_data;
use crate::nav::{Caps, DoorUser, LinkKind};
use crate::scene::Scene;

const PICKER: DoorUser = DoorUser::Pc { pick: true };
const HERO: DoorUser = DoorUser::Pc { pick: false };

fn scene(mission: &str, team: &[&str]) -> Option<Scene> {
    let gd = test_game_data()?;
    let team: Vec<String> = team.iter().map(|t| t.to_string()).collect();
    let mut s = Scene::load_with_team(&gd, mission, Some(&team)).unwrap();
    s.ai.perception = false;
    Some(s)
}

fn doors(s: &Scene, kind: LinkKind) -> Vec<usize> {
    let nav = s.nav.as_ref().unwrap();
    (0..nav.links.len())
        .filter(|&i| {
            let l = &nav.links[i];
            l.kind == kind && l.enabled && l.door_active && l.start_ok[0] && l.start_ok[1] && nav.door_of_link(i).is_some()
        })
        .collect()
}

fn house_door(s: &Scene) -> usize {
    let nav = s.nav.as_ref().unwrap();
    doors(s, LinkKind::BuildingDoor).into_iter().find(|&i| nav.links[i].stop == 1).unwrap()
}

fn isolate_guard(s: &mut Scene) -> (usize, usize) {
    let g = s.ai.npcs.iter().position(|n| {
        n.role == Role::Guard && !n.ranged && s.door_user_of(n.sprite) == DoorUser::Soldier
    }).unwrap();
    let gs = s.ai.npcs[g].sprite;
    for k in 0..s.ai.npcs.len() {
        let sp = s.ai.npcs[k].sprite;
        s.ai.set_lock(sp, crate::ai::LockOwner::Script, k != g);
    }
    (g, gs)
}

fn set_flags(s: &mut Scene, link: usize, flags: [bool; 4]) {
    let di = s.nav.as_ref().unwrap().door_of_link(link).unwrap();
    s.world.patches.set_gate_flags(di, flags, s.nav.as_mut());
}

fn put(s: &mut Scene, i: usize, li: usize, side: usize) {
    let nav = s.nav.as_ref().unwrap();
    let l = &nav.links[li];
    let e = if side == 0 { l.a } else { l.b };
    let (layer, inside) = (nav.areas[e.area].layer, nav.areas[e.area].interior);
    let sp = &mut s.sprites[i];
    let m = sp.motion.as_deref_mut().unwrap();
    (m.pos, m.area, m.layer, m.path, m.next) = (e.pos, Some(e.area), layer, Vec::new(), 0);
    m.climb = Default::default();
    m.climb.inside = inside;
    sp.hidden = inside;
    sp.pos = m.feet();
}

#[test]
fn each_kind_of_character_has_its_own_lock() {
    let Some(mut s) = scene("H01_Lin_VL", &["RobinHood"]) else { return };
    let house = house_door(&s);
    let gate = doors(&s, LinkKind::Door)[0];
    let users = [HERO, PICKER, DoorUser::Soldier, DoorUser::Rider, DoorUser::Civilian];
    for (li, flags, want) in [
        (gate, [false; 4], [true; 5]),
        (gate, [true, false, false, false], [false, false, true, true, true]),
        (gate, [true, true, true, true], [false, true, false, false, false]),
        (gate, [false, true, false, false], [true, true, false, false, true]),
        (gate, [false, false, true, false], [true, true, true, true, false]),
        // A rider never enters a house.
        (house, [false; 4], [true, true, true, false, true]),
    ] {
        set_flags(&mut s, li, flags);
        let nav = s.nav.as_ref().unwrap();
        assert_eq!(users.map(|u| nav.is_link_open(li, u)), want, "door {li} flags {flags:?}");
    }
    let nav = s.nav.as_ref().unwrap();
    for (li, l) in nav.links.iter().enumerate().filter(|(_, l)| l.enabled && l.door_active) {
        if let LinkKind::Lift { kind } = l.kind {
            assert!(!nav.is_link_open(li, DoorUser::Rider));
            assert_eq!(nav.is_link_open(li, DoorUser::Civilian), kind == 1, "lift kind {kind}");
        }
    }
}

#[test]
fn soldier_stops_at_a_door_locked_for_soldiers_only() {
    for (flags, crosses) in [([true, false, true, false], true), ([false, true, false, false], false)] {
        let Some(mut s) = scene("H01_Lin_VL", &["RobinHood"]) else { return };
        let li = house_door(&s);
        set_flags(&mut s, li, [false; 4]);
        let g = s.ai.npcs.iter().find(|n| n.role == Role::Guard && s.door_user_of(n.sprite) == DoorUser::Soldier).unwrap().sprite;
        s.ai.enabled = false;
        put(&mut s, g, li, 0);
        let nav = s.nav.as_ref().unwrap();
        let (a, b) = (nav.links[li].a, nav.links[li].b);
        let path = nav.find_path_caps(a.area, a.pos, b.area, b.pos, Caps::npc(DoorUser::Soldier)).unwrap();
        let rhs = s.sprites[g].rhs.clone();
        let obj = &rhs.objects[s.sprites[g].object];
        let m = s.sprites[g].motion.as_deref_mut().unwrap();
        assert!(m.follow(path, false, obj, &crate::anim::AnimTable::new(obj)));
        set_flags(&mut s, li, flags);
        for t in 1..=400 {
            s.step(t);
        }
        let m = s.sprites[g].motion.as_deref().unwrap();
        assert!(!m.is_moving());
        assert_eq!(m.area, Some(if crosses { b.area } else { a.area }), "flags {flags:?}");
    }
}

#[test]
fn lock_picker_opens_a_locked_door() {
    let Some(mut s) = scene("S01_Not_VL", &["RobinHood", "Friar Tuck"]) else { return };
    s.ai.enabled = false;
    let hero = |s: &Scene, u: DoorUser| s.heroes().into_iter().find(|&h| s.actions.heroes.contains_key(&h) && s.door_user_of(h) == u).unwrap();
    let (robin, tuck) = (hero(&s, HERO), hero(&s, PICKER));
    let li = house_door(&s);
    let house = s.nav.as_ref().unwrap().links[li].b.area;
    for d in doors(&s, LinkKind::BuildingDoor) {
        if s.nav.as_ref().unwrap().links[d].b.area == house {
            set_flags(&mut s, d, [true, true, true, d == li]);
        }
    }
    put(&mut s, robin, li, 0);
    put(&mut s, tuck, li, 0);
    {
        use crate::game::context_cursor;
        use crate::ui::hud::{CursorKind, Hud};
        let gd = crate::gamedata::test_game_data().unwrap();
        let hud = Hud::new(&gd, &crate::text::TextSystem::load(&gd).unwrap(), &s).unwrap();
        let feet = s.nav.as_ref().unwrap().links[li].door.unwrap();
        let free = |s: &Scene, p| s.door_at(p) == Some(li) && s.hero_at(p, 0).is_none() && s.npc_at(p, 0).is_none() && s.target_at_tick(p, 0).is_none();
        let p = (0..60).map(|k| (feet.0, feet.1 - 60.0 + k as f32)).find(|&p| free(&s, p)).expect("a free spot on the door");
        let cur = |s: &Scene, sel: &[usize]| context_cursor(s, &hud, sel, None, p, 0);
        assert_eq!(cur(&s, &[robin]), CursorKind::Locked);
        assert_eq!(cur(&s, &[robin, tuck]), CursorKind::Locked);
        assert_eq!(cur(&s, &[tuck]), CursorKind::PickLock);
        set_flags(&mut s, li, [true, true, true, false]);
        assert_eq!(cur(&s, &[tuck]), CursorKind::PickLockNo);
        set_flags(&mut s, li, [true, true, true, true]);
    }
    let far = s.nav.as_ref().unwrap().links[li].b;
    assert_eq!(s.order_move_into(&[robin], far.area, far.pos, false), 0);
    assert_eq!(s.order_move_into(&[tuck], far.area, far.pos, false), 1);
    let mut t = 0;
    while s.sprites[tuck].anim != 239 {
        t += 1;
        assert!(t < 200, "never started on the lock");
        s.step(t);
    }
    s.order_stop(&[tuck]);
    s.step(t + 1);
    assert!(!s.sprites[tuck].motion.as_deref().unwrap().is_moving());
    assert!(s.nav.as_ref().unwrap().is_door_lockpickable(li));
    assert_eq!(s.order_move_into(&[tuck], far.area, far.pos, false), 1);
    let mut picking = 0;
    for k in t + 2..t + 600 {
        s.step(k);
        picking += u32::from(s.sprites[tuck].anim == 239);
    }
    assert!(picking > 10, "pick anim shown for {picking} ticks");
    let m = s.sprites[tuck].motion.as_deref().unwrap();
    assert!(m.climb.inside && m.area == Some(house), "Tuck is in the house");
    let nav = s.nav.as_ref().unwrap();
    assert_eq!(nav.links[li].door_flags, [false; 4]);
    assert_eq!(s.world.patches.door_flags[nav.door_of_link(li).unwrap()], [false; 4]);
    assert_eq!(s.order_move_into(&[robin], far.area, far.pos, false), 1, "open for Robin too");
}

#[test]
fn half_picked_lock_is_saved() {
    use crate::save::codec::{BinReader, BinWriter};
    let c = crate::climb::ClimbState {
        at_link: Some(3),
        pick: Some(crate::climb::Pick { link: 7, elapsed: 12 }),
        ..Default::default()
    };
    let mut w = BinWriter::new();
    c.serialize_state(&mut w);
    let bytes = w.into_bytes();
    assert_eq!(crate::climb::ClimbState::restore_state(&mut BinReader::new(&bytes)).unwrap(), c);
}

/// Without the flag, or with the door locked for soldiers, he does not go in.
#[test]
fn lost_hero_is_searched_for_in_the_house() {
    use crate::ai::{SEEK_FLAG_LOOK_DIRECTED, SEEK_FLAG_LOST_ENEMY};
    for (flags, locked, found) in [(SEEK_FLAG_LOST_ENEMY, false, true), (SEEK_FLAG_LOST_ENEMY, true, false), (SEEK_FLAG_LOOK_DIRECTED, false, false)] {
        let Some(mut s) = scene("H01_Lin_VL", &["RobinHood"]) else { return };
        let h = s.heroes()[0];
        let li = house_door(&s);
        let (a, b) = (s.nav.as_ref().unwrap().links[li].a, s.nav.as_ref().unwrap().links[li].b);
        for d in doors(&s, LinkKind::BuildingDoor) {
            set_flags(&mut s, d, if d == li { [false, locked, false, false] } else { [true; 4] });
        }
        let (g, gs) = isolate_guard(&mut s);
        s.ai.restore_seek_point_states(&vec![(u64::MAX / 2, true); s.ai.seek_points.len()]);
        put(&mut s, h, li, 1);
        put(&mut s, gs, li, 0);
        s.ai.perception = true;
        let dir = crate::anim::dir_from_vector(b.pos.0 - a.pos.0, b.pos.1 - a.pos.1);
        let nav = s.nav.as_ref().unwrap();
        let off = crate::actions::items::dir_offset((dir + 8) & 15, 30.0);
        let spot = nav.areas[a.area].nearest_free((a.pos.0 + off.0, a.pos.1 + off.1), nav.half, 8).unwrap();
        let dir = crate::anim::dir_from_vector(a.pos.0 - spot.0, a.pos.1 - spot.1);
        let mut ai = std::mem::take(&mut s.ai);
        ai.start_seek_search_dir(&mut s, g, spot, 0.0, flags, Some(dir), 1);
        s.ai = ai;
        let (mut went_in, mut attacked) = (false, false);
        for t in 1..=900 {
            s.step(t);
            went_in |= s.sprites[gs].motion.as_deref().unwrap().climb.inside;
            if s.ai.npcs[g].main == main_state::ATTACKING {
                attacked = true;
                break;
            }
        }
        assert_eq!((went_in, attacked), (found, found), "flags {flags:#x} locked {locked} sub {}", sub::name(s.ai.npcs[g].sub));
        if found {
            for c in [h, gs] {
                assert!(!s.sprites[c].hidden, "out of the house");
                assert_eq!(s.sprites[c].motion.as_deref().unwrap().area, Some(a.area));
            }
            assert_eq!(s.ai.npcs[g].target, Some(h));
        }
    }
}

#[test]
fn officer_sends_the_soldier_who_asks_him() {
    use crate::ai::dispatch as d;
    use crate::actions::{Heard, HeardKind};
    let Some(mut s) = scene("H01_Lin_VL", &["RobinHood"]) else { return };
    s.ai.perception = true;
    let robin = s.heroes()[0];
    s.ai.set_invisible(robin, true);
    let nav = s.nav.clone().unwrap();
    s.ai.prisms.clear();
    s.ai.area_prism.clear();
    let foot = |s: &Scene, k: usize| {
        let n = &s.ai.npcs[k];
        n.role == Role::Guard && !n.ranged && s.door_user_of(n.sprite) == DoorUser::Soldier && !s.sprites[n.sprite].hidden
    };
    let (a, at) = (0..s.ai.npcs.len())
        .filter(|&k| foot(&s, k))
        .find_map(|k| {
            let m = s.sprites[s.ai.npcs[k].sprite].motion.as_deref()?;
            let area = m.area?;
            let p = m.pos;
            [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)].into_iter().find_map(|(x, y)| {
                let q = (p.0 + x * 90.0, p.1 + y * 90.0);
                let r = (p.0 + x * 180.0, p.1 + y * 180.0);
                (nav.areas[area].point_free(q, nav.half) && nav.areas[area].segment_free(p, r, nav.half)).then_some((k, (p, q, r)))
            })
        })
        .expect("open ground");
    let b = (0..s.ai.npcs.len()).find(|&k| k != a && foot(&s, k)).unwrap();
    let (sa, sb) = (s.ai.npcs[a].sprite, s.ai.npcs[b].sprite);
    let (area, layer) = { let m = s.sprites[sa].motion.as_deref().unwrap(); (m.area, m.layer) };
    for k in 0..s.ai.npcs.len() {
        let sp = s.ai.npcs[k].sprite;
        s.ai.set_lock(sp, crate::ai::LockOwner::Script, k != a && k != b);
    }
    for (sp, p) in [(sa, at.1), (sb, at.0)] {
        let m = s.sprites[sp].motion.as_deref_mut().unwrap();
        (m.pos, m.area, m.layer, m.path, m.next) = (p, area, layer, Vec::new(), 0);
        s.sprites[sp].pos = s.sprites[sp].motion.as_deref().unwrap().feet();
    }
    for k in [a, b] {
        let m = s.sprites[s.ai.npcs[k].sprite].motion.as_deref().unwrap();
        let home = (m.pos, m.dir);
        let n = &mut s.ai.npcs[k];
        (n.path, n.posted, n.home, n.main, n.sub, n.until, n.squad) = (None, true, home, main_state::DEFAULT, sub::ONPOST, u64::MAX, Vec::new());
    }
    s.actions.set_soldier_curiosity(sa, 0);
    s.actions.set_soldier_curiosity(sb, 60);
    s.actions.set_soldier_rank(sa, 1);
    s.actions.set_soldier_rank(sb, 0);
    s.ai.restore_seek_point_states(&vec![(u64::MAX / 2, true); s.ai.seek_points.len()]);
    s.actions.stimuli.heard.push(Heard { pos: at.2, z: 0.0, radius: 400.0, source: usize::MAX, kind: HeardKind::Whistle, to: None });
    let (mut soldier, mut officer) = (Vec::new(), Vec::new());
    for t in 1..=2500 {
        s.step(t);
        for (log, k) in [(&mut officer, a), (&mut soldier, b)] {
            if log.last() != Some(&s.ai.npcs[k].sub) {
                log.push(s.ai.npcs[k].sub);
            }
        }
        if soldier.contains(&d::GIVE_REPORT) && officer.last() == Some(&sub::ONPOST) && soldier.last() == Some(&sub::ONPOST) {
            break;
        }
    }
    let in_order = |log: &[u8], want: &[u8]| {
        let mut it = log.iter();
        assert!(want.iter().all(|w| it.any(|x| x == w)), "{log:x?} lacks {want:x?}; officer {officer:x?} soldier {soldier:x?}");
    };
    in_order(&officer, &[sub::SEEKING_JUST_WATCHING, d::LOOK_FOR_MAN_1, d::CALL_SOLDIER, d::WAIT_FOR_SOLDIER, d::INSTRUCT_SOLDIER, d::WAIT_FOR_INSTRUCTED_SOLDIER, d::GET_REPORT, sub::ONPOST]);
    in_order(&soldier, &[d::ASKING_OFFICER, d::CALLED_BY_OFFICER, d::GO_TO_OFFICER, d::GET_INSTRUCTED, sub::SEEKPOINT, d::RETURN_TO_OFFICER, d::GIVE_REPORT, sub::ONPOST]);
}

/// The guard must preserve the lost-enemy house search and follow him inside, bringing both out to fight.
#[test]
fn chased_hero_fleeing_into_house_is_searched_for_indoors() {
    let Some(mut s) = scene("H01_Lin_VL", &["RobinHood"]) else { return };
    let h = s.heroes()[0];
    let li = house_door(&s);
    let (a, b) = (s.nav.as_ref().unwrap().links[li].a, s.nav.as_ref().unwrap().links[li].b);
    for d in doors(&s, LinkKind::BuildingDoor) {
        set_flags(&mut s, d, if d == li { [false; 4] } else { [true; 4] });
    }
    let (g, gs) = isolate_guard(&mut s);
    s.ai.restore_seek_point_states(&vec![(u64::MAX / 2, true); s.ai.seek_points.len()]);
    let nav = s.nav.clone().unwrap();
    let into_dir = crate::anim::dir_from_vector(b.pos.0 - a.pos.0, b.pos.1 - a.pos.1);
    let back = crate::actions::items::dir_offset((into_dir + 8) & 15, 70.0);
    let gpos = nav.areas[a.area].nearest_free((a.pos.0 + back.0, a.pos.1 + back.1), nav.half, 24).unwrap();
    put(&mut s, h, li, 0);
    put(&mut s, gs, li, 0);
    {
        let m = s.sprites[gs].motion.as_deref_mut().unwrap();
        m.pos = gpos;
        s.sprites[gs].pos = m.feet();
    }
    s.ai.perception = true;
    {
        let n = &mut s.ai.npcs[g];
        (n.main, n.sub, n.target, n.last_seen, n.lost) = (main_state::ATTACKING, sub::RUNNING_TO_ENEMY, Some(h), a.pos, 0);
    }
    assert_eq!(s.order_move_into(&[h], b.area, b.pos, true), 1);
    let (mut robin_in, mut guard_in, mut fought_out) = (false, false, false);
    for t in 1..=1200 {
        s.step(t);
        if s.sprites[h].motion.as_deref().unwrap().climb.inside {
            robin_in = true;
        }
        if s.sprites[gs].motion.as_deref().unwrap().climb.inside {
            guard_in = true;
        }
        if robin_in && guard_in && !s.sprites[h].hidden && !s.sprites[gs].hidden && s.ai.npcs[g].main == main_state::ATTACKING {
            fought_out = true;
            break;
        }
    }
    assert!(robin_in, "Robin entered the house");
    assert!(guard_in, "chasing guard searched inside the house (sub={})", sub::name(s.ai.npcs[g].sub));
    assert!(fought_out, "guard found Robin inside and pulled him out");
}

/// A posted guard who ends a search inside a house must still walk out to his outside post even if his
/// post happens to lie within 4 px of the interior node's 2D coordinates.
#[test]
fn posted_guard_inside_house_walks_out_on_resume() {
    let Some(mut s) = scene("H01_Lin_VL", &["RobinHood"]) else { return };
    let li = house_door(&s);
    let (a, b) = (s.nav.as_ref().unwrap().links[li].a, s.nav.as_ref().unwrap().links[li].b);
    set_flags(&mut s, li, [false; 4]);
    let (g, gs) = isolate_guard(&mut s);
    put(&mut s, gs, li, 1);
    {
        let n = &mut s.ai.npcs[g];
        (n.path, n.posted, n.home, n.main, n.sub, n.until) = (None, true, (b.pos, 0), main_state::WONDERING, sub::WONDERING_WATCHING, 5);
    }
    let nav = s.nav.clone().unwrap();
    let near_out = nav.areas[a.area].nearest_free(b.pos, nav.half, 32).unwrap();
    s.ai.npcs[g].home.0 = near_out;
    s.sprites[gs].motion.as_deref_mut().unwrap().pos = near_out;
    s.sprites[gs].pos = s.sprites[gs].motion.as_deref().unwrap().feet();
    for t in 1..=500 {
        s.step(t);
    }
    let m = s.sprites[gs].motion.as_deref().unwrap();
    assert!(!m.climb.inside && !s.sprites[gs].hidden, "guard stayed inside the house on post");
}

#[test]
fn lock_pick_handles_inplace_order_damage_ko_and_save_load() {
    let Some(mut s) = scene("S01_Not_VL", &["RobinHood", "Friar Tuck"]) else { return };
    s.ai.enabled = false;
    let tuck = s.heroes().into_iter().find(|&h| s.actions.heroes.contains_key(&h) && s.door_user_of(h) == PICKER).unwrap();
    let li = house_door(&s);
    let house = s.nav.as_ref().unwrap().links[li].b.area;
    for d in doors(&s, LinkKind::BuildingDoor) {
        if s.nav.as_ref().unwrap().links[d].b.area == house {
            set_flags(&mut s, d, [true, true, true, d == li]);
        }
    }
    put(&mut s, tuck, li, 0);
    let far = s.nav.as_ref().unwrap().links[li].b;

    assert_eq!(s.order_move_into(&[tuck], far.area, far.pos, false), 1);
    let mut t = 0u64;
    while s.sprites[tuck].anim != 239 {
        t += 1;
        assert!(t < 200);
        s.step(t);
    }
    let here = s.sprites[tuck].motion.as_deref().unwrap().pos;
    let here_area = s.sprites[tuck].motion.as_deref().unwrap().area.unwrap();
    s.order_move_into(&[tuck], here_area, here, false);
    t += 1;
    s.step(t);
    let m = s.sprites[tuck].motion.as_deref().unwrap();
    assert!(m.climb.pick.is_none(), "pick cancelled by in-place order");
    assert!(m.climb.at_link.is_none(), "at_link cleared by in-place order");
    assert_ne!(s.sprites[tuck].anim, 239, "hero must not stay frozen in pick-lock anim 239");
    assert!(s.nav.as_ref().unwrap().is_door_lockpickable(li), "door still locked");

    assert_eq!(s.order_move_into(&[tuck], far.area, far.pos, false), 1);
    let start = t;
    while s.sprites[tuck].anim != 239 {
        t += 1;
        assert!(t < start + 200);
        s.step(t);
    }
    s.on_hero_hit(tuck, None, crate::actions::Hit { health: 5, ko: 0 });
    assert!(s.sprites[tuck].motion.as_deref().unwrap().climb.pick.is_none());
    for _ in 0..600 {
        t += 1;
        s.step(t);
        if s.sprites[tuck].motion.as_deref().unwrap().climb.inside {
            break;
        }
    }
    assert!(s.sprites[tuck].motion.as_deref().unwrap().climb.inside, "resumed pick and entered after non-lethal hit");
    assert_eq!(s.nav.as_ref().unwrap().links[li].door_flags, [false; 4]);

    set_flags(&mut s, li, [true, true, true, true]);
    put(&mut s, tuck, li, 0);
    assert_eq!(s.order_move_into(&[tuck], far.area, far.pos, false), 1);
    let start = t;
    while s.sprites[tuck].anim != 239 {
        t += 1;
        assert!(t < start + 200);
        s.step(t);
    }
    s.on_hero_hit(tuck, None, crate::actions::Hit { health: 0, ko: 400 });
    t += 1;
    s.step(t);
    let m = s.sprites[tuck].motion.as_deref().unwrap();
    assert!(m.climb.pick.is_none() && m.climb.at_link.is_none(), "KO clears pick and at_link");
    assert!(s.nav.as_ref().unwrap().is_door_lockpickable(li), "door stays locked on KO");

    let team: Vec<String> = ["RobinHood", "Friar Tuck"].iter().map(|t| t.to_string()).collect();
    let mut s2 = scene("S01_Not_VL", &["RobinHood", "Friar Tuck"]).unwrap();
    s2.ai.enabled = false;
    let tuck2 = s2.heroes().into_iter().find(|&h| s2.actions.heroes.contains_key(&h) && s2.door_user_of(h) == PICKER).unwrap();
    for d in doors(&s2, LinkKind::BuildingDoor) {
        if s2.nav.as_ref().unwrap().links[d].b.area == house {
            set_flags(&mut s2, d, [true, true, true, d == li]);
        }
    }
    put(&mut s2, tuck2, li, 0);
    assert_eq!(s2.order_move_into(&[tuck2], far.area, far.pos, false), 1);
    let mut t2 = 0u64;
    while s2.sprites[tuck2].motion.as_deref().and_then(|m| m.climb.pick).is_none_or(|p| p.elapsed < 5) {
        t2 += 1;
        assert!(t2 < 200);
        s2.step(t2);
    }
    let header = crate::save::SaveHeader {
        version: crate::save::SAVE_VERSION,
        mission_name: "S01_Not_VL".into(),
        mission_title: "S01".into(),
        timestamp_secs: 0,
        sim_tick: t2,
        difficulty: crate::ui::Difficulty::default(),
        in_campaign: false,
    };
    let blob = crate::save::encode_mission_save_with_team(&header, &crate::save::SessionState::default(), &s2, None, &team).unwrap();
    let decoded = crate::save::decode_mission_save(&blob).unwrap();
    let mut loaded = scene("S01_Not_VL", &["RobinHood", "Friar Tuck"]).unwrap();
    decoded.restore(&mut loaded, None).unwrap();
    assert!(loaded.sprites[tuck2].motion.as_deref().unwrap().climb.pick.is_some());
    for _ in 0..600 {
        t2 += 1;
        loaded.step(t2);
        if loaded.sprites[tuck2].motion.as_deref().unwrap().climb.inside {
            break;
        }
    }
    assert!(loaded.sprites[tuck2].motion.as_deref().unwrap().climb.inside, "reloaded picker unlocked and entered");
    assert_eq!(loaded.nav.as_ref().unwrap().links[li].door_flags, [false; 4]);
}

fn place_at(s: &mut Scene, i: usize, pos: (f32, f32), area: usize, layer: u16) {
    let sp = &mut s.sprites[i];
    sp.hidden = false;
    let m = sp.motion.as_deref_mut().unwrap();
    m.pos = pos;
    m.area = Some(area);
    m.layer = layer;
    m.path.clear();
    m.next = 0;
    m.climb = Default::default();
}

#[test]
fn s02_sacristy_secret_door_takes_merry_men_through() {
    use crate::script::ScriptRuntime;

    let Some(gd) = crate::gamedata::test_game_data() else { return };
    let mut s = Scene::load_with_team(&gd, "S02_Lei_MP", Some(&["RobinHood".into()])).unwrap();
    let mut rt = ScriptRuntime::load(&gd, &s).unwrap().unwrap();
    rt.popup_auto_close = Some(1);
    rt.start(&s);
    rt.apply(&mut s);
    s.step(1);
    rt.tick(&mut s);
    rt.apply(&mut s);

    let l25 = s.nav.as_ref().unwrap().door_links[25].expect("gate 25 link");
    let l26 = s.nav.as_ref().unwrap().door_links[26].expect("gate 26 link");
    assert!(!s.nav.as_ref().unwrap().links[l26].trigger_active);

    let robin = s.heroes()[0];
    let prison_area = s.nav.as_ref().unwrap().resolve((255.0, 1045.0), Some(2), 32).unwrap().0;
    place_at(&mut s, robin, (255.0, 1045.0), prison_area, 2);
    for t in 2..=15 {
        s.step(t);
        rt.tick(&mut s);
        rt.apply(&mut s);
    }
    let open_pc = DoorUser::Pc { pick: false };
    assert!(
        s.nav.as_ref().unwrap().links[l25].trigger_active
            && s.nav.as_ref().unwrap().is_link_open(l25, open_pc)
    );
    assert!(
        s.nav.as_ref().unwrap().links[l26].trigger_active
            && s.nav.as_ref().unwrap().is_link_open(l26, open_pc)
    );

    let will = s
        .heroes()
        .into_iter()
        .find(|&h| s.sprites[h].label.starts_with("WillScarlet"))
        .expect("Will Scarlet active");
    let sacristy_area = s.nav.as_ref().unwrap().links[l26].a.area;
    let sacristy_layer = s.nav.as_ref().unwrap().areas[sacristy_area].layer;
    place_at(&mut s, robin, (1450.0, 820.0), sacristy_area, sacristy_layer);
    place_at(&mut s, will, (1470.0, 835.0), sacristy_area, sacristy_layer);
    let clicked = s.door_at((1505.0, 770.0));
    assert_eq!(clicked, Some(l26), "clicking the sacristy door polygon picks gate 26");
    let moved = s.order_through_door(&[robin, will], l26, true);
    assert_eq!(moved, 2, "both Robin and Will must receive a through-passage order");

    for t in 11..=400 {
        s.step(t);
    }
    let exit_a = s.nav.as_ref().unwrap().links[l25].a;
    for h in [robin, will] {
        let sp = &s.sprites[h];
        let m = sp.motion.as_deref().unwrap();
        assert!(!sp.hidden && !m.climb.inside, "{} must emerge outside, not stay hidden inside", sp.label);
        assert_eq!(m.area, Some(exit_a.area), "{} must emerge in the SE exit area", sp.label);
        let d = (m.pos.0 - exit_a.pos.0).hypot(m.pos.1 - exit_a.pos.1);
        assert!(d < 80.0, "{} emerged too far from gate 25: dist={d}", sp.label);
    }
}

#[test]
fn sherwood_stream_blocked_except_fallen_trunk_crossing() {
    use crate::script::ScriptRuntime;

    let Some(gd) = crate::gamedata::test_game_data() else { return };
    let mut s = Scene::load_with_team(&gd, "Sherwood", Some(&["RobinHood".into()])).unwrap();
    let nav = s.nav.as_ref().unwrap();
    assert!(!nav.areas[0].contains((1415.0, 380.0)), "stream water must be blocked in STAT");
    assert!(nav.areas[0].contains((1480.0, 440.0)), "fallen trunk midpoint must be walkable");
    let path = nav.find_path(0, (1376.0, 486.0), 0, (1624.0, 336.0));
    assert!(path.is_some(), "pathfinder must route across the fallen trunk");

    let mut rt = ScriptRuntime::load(&gd, &s).unwrap().unwrap();
    rt.host.hq.in_hq = true;
    rt.host.hq.chosen = 0;
    rt.host.hq.band_profiles = vec![0];
    rt.start(&s);
    rt.apply(&mut s);

    let robin = s.heroes()[0];
    place_at(&mut s, robin, (1376.0, 486.0), 0, 0);
    assert_eq!(s.order_move(&[robin], (1624.0, 336.0), true), 1);
    let mut crossed = false;
    for t in 1..=350 {
        s.step(t);
        rt.tick(&mut s);
        rt.apply(&mut s);
        if s.feet_of(robin).0 > 1545.0 {
            crossed = true;
        }
    }
    assert!(crossed, "Robin must cross the fallen trunk onto the east bank");
    let back = s.feet_of(robin);
    assert!(back.0 < 1450.0, "with no mission chosen, SendAway returns Robin west of the log (got {back:?})");

    let mut s2 = Scene::load_with_team(&gd, "Sherwood", Some(&["RobinHood".into()])).unwrap();
    let mut rt2 = ScriptRuntime::load(&gd, &s2).unwrap().unwrap();
    let chosen = crate::campaign::id_value("HB");
    rt2.host.hq.in_hq = true;
    rt2.host.hq.chosen = chosen;
    rt2.host.campaign_current = chosen;
    rt2.host.hq.hq_method = 5;
    rt2.host.hq.band_profiles = vec![0];
    rt2.start(&s2);
    rt2.apply(&mut s2);
    let robin2 = s2.heroes()[0];
    place_at(&mut s2, robin2, (1376.0, 486.0), 0, 0);
    assert_eq!(s2.order_move(&[robin2], (1624.0, 336.0), true), 1);
    for t in 1..=250 {
        s2.step(t);
        rt2.tick(&mut s2);
        rt2.apply(&mut s2);
    }
    let east = s2.feet_of(robin2);
    assert!(east.0 > 1550.0, "with a mission chosen, Robin stays across the stream (got {east:?})");
    assert!(rt2.host.hq.team.contains(&0), "crossing into Zone_de_deployement adds Robin to the team");
}

#[test]
fn carried_body_follows_the_carrier_inside_and_back_out() {
    let Some(mut s) = scene("H02_Not_EC", &["LittleJohn"]) else { return };
    s.ai.enabled = false;
    let h = s.heroes()[0];
    let body = *s.actions.npcs.keys().find(|&&i| s.placed_dead(i)).unwrap();
    let door = house_door(&s);
    set_flags(&mut s, door, [false; 4]);
    put(&mut s, h, door, 0);
    put(&mut s, body, door, 0);
    s.actions.heroes.get_mut(&h).unwrap().carrying = Some(body);
    s.actions.npcs.get_mut(&body).unwrap().carried_by = Some(h);
    let link = s.nav.as_ref().unwrap().links[door].clone();
    let mut tick = 0;
    for (end, inside) in [(link.b, true), (link.a, false)] {
        assert_eq!(s.order_move_into(&[h], end.area, end.pos, false), 1);
        for _ in 0..200 {
            tick += 1;
            s.step(tick);
            if !s.sprites[h].motion.as_ref().unwrap().is_moving() {
                break;
            }
        }
        assert_eq!(s.sprites[h].hidden, inside);
        assert_eq!(s.sprites[body].hidden, inside);
        assert_eq!(s.inside_building(body), inside);
        assert_eq!(s.actions.heroes[&h].carrying, Some(body));
    }
}

#[test]
fn carried_body_changes_layer_with_john_on_a_ladder() {
    let Some(mut s) = scene("H03_Der_MK", &["LittleJohn"]) else { return };
    s.ai.enabled = false;
    let h = s.heroes().into_iter().find(|&i| s.sprites[i].label.starts_with("LittleJohn")).unwrap();
    let body = *s.actions.npcs.keys().find(|&&i| s.placed_dead(i)).unwrap();
    let links = &s.nav.as_ref().unwrap().links;
    let (bottom, top) = links.iter().enumerate().find_map(|(i, l)| {
        if l.kind != (LinkKind::Lift { kind: 2 }) || l.stop != 5 {
            return None;
        }
        let top = links.iter().find(|t| t.kind == l.kind && t.stop == 4 && t.b.area == l.b.area)?;
        Some((i, top.a))
    }).unwrap();
    put(&mut s, h, bottom, 0);
    put(&mut s, body, bottom, 0);
    s.actions.heroes.get_mut(&h).unwrap().carrying = Some(body);
    s.actions.npcs.get_mut(&body).unwrap().carried_by = Some(h);
    assert_eq!(s.order_move_into(&[h], top.area, top.pos, false), 1);
    for tick in 1..=500 {
        s.step(tick);
        let john = s.sprites[h].motion.as_ref().unwrap();
        let carried = s.sprites[body].motion.as_ref().unwrap();
        assert_eq!((carried.pos, carried.area, carried.layer), (john.pos, john.area, john.layer));
        if !john.is_moving() {
            assert_eq!(john.area, Some(top.area));
            return;
        }
    }
    panic!("John did not reach the top");
}

#[test]
fn lincoln_hall_passage_beats_nearby_jump() {
    use crate::game::{MovePick, context_cursor, movement_pick};
    use crate::ui::{CursorKind, Hud};

    let Some(gd) = test_game_data() else { return };
    let mut s = Scene::load(&gd, "H01_Lin_VL").unwrap();
    let h = s.start_hero().unwrap();
    let li = s.nav.as_ref().unwrap().door_links[1].unwrap();
    put(&mut s, h, li, 1);
    let p = (1246., 724.);
    assert_eq!(s.door_at(p), None, "frameless passage");
    assert_eq!(s.crossing_at(h, p), None, "jump starts on flat 88, not 81");
    assert_eq!(movement_pick(&s, &[h], p), MovePick::Door(li));

    let hud = Hud::new(&gd, &crate::text::TextSystem::load(&gd).unwrap(), &s).unwrap();
    assert_eq!(context_cursor(&s, &hud, &[h], None, p, 0), CursorKind::Door);
    assert_eq!(s.order_through_door(&[h], li, false), 1);
    assert!(s.sprites[h].motion.as_ref().unwrap().path.iter().any(|step| step.link == Some(li)));

    let jump = (1223., 746.5);
    let nav = s.nav.as_ref().unwrap();
    let ji = nav.links.iter().position(|l| l.b.pos == jump).unwrap();
    put(&mut s, h, ji, 0);
    assert!(matches!(movement_pick(&s, &[h], jump), MovePick::Landing((_, _, false))));
}

/// `0x4cc753..0x4cc849`: only below a ledge that takes Little John's hands.
#[test]
fn the_ledge_that_needs_a_boost_shows_where() {
    let Some(gd) = test_game_data() else { return };
    let mut s = Scene::load(&gd, "S01_Not_VL").unwrap();
    let robin = s.start_hero().unwrap();
    let flat = |s: &Scene, k: usize| s.nav.as_ref().unwrap().flat[k].unwrap();
    let (stairs, bridge, ledge) = (flat(&s, 88), flat(&s, 77), (655., 1398.));
    place_at(&mut s, robin, (680., 1540.), stairs, 0);
    assert_eq!(s.boost_spot(&[robin], ledge), Some((671., 1520.)));
    place_at(&mut s, robin, (1018., 1555.), bridge, 1);
    assert_eq!(s.boost_spot(&[robin], (1094., 1482.)), None, "he jumps that alone");
}

#[test]
fn nottingham_rampart_cursor_depends_on_the_takeoff_area() {
    use crate::game::{MovePick, context_cursor, movement_pick};
    use crate::ui::{CursorKind, Hud};

    let Some(gd) = test_game_data() else { return };
    let mut s = Scene::load(&gd, "H02_Not_EC").unwrap();
    let hud = Hud::new(&gd, &crate::text::TextSystem::load(&gd).unwrap(), &s).unwrap();
    let robin = s.start_hero().unwrap();
    let john = s.heroes().into_iter().find(|&h| s.sprites[h].label.starts_with("LittleJohn")).unwrap();
    let n = s.nav.as_ref().unwrap();
    let (bridge, roof) = (n.flat[77].unwrap(), n.flat[115].unwrap());
    let low = (982., 1537.);
    let high = (1094., 1482.);
    // Within the old 40 px snap, but the PC is on a different part of the map.
    assert_eq!(movement_pick(&s, &[robin], low), MovePick::Ground);
    assert_eq!(context_cursor(&s, &hud, &[robin], None, low, 0), CursorKind::Default);
    place_at(&mut s, robin, (1018., 1555.), bridge, 1);
    assert_eq!(movement_pick(&s, &[robin], low), MovePick::Ground);
    assert_eq!(context_cursor(&s, &hud, &[robin], None, high, 0), CursorKind::JumpUp);
    assert_eq!(movement_pick(&s, &[john, robin], high), MovePick::Landing((roof, (1094., 1482.5), true)));
    assert_eq!(movement_pick(&s, &[john], high), MovePick::Ground);
    assert_eq!(movement_pick(&s, &[robin], (1065., 1482.)), MovePick::Ground, "outside the roof polygon");
    place_at(&mut s, robin, (1094., 1482.), roof, 7);
    assert_eq!(context_cursor(&s, &hud, &[robin], None, low, 0), CursorKind::JumpDown);
    assert_eq!(movement_pick(&s, &[robin], (1000., 1600.)), MovePick::Landing((bridge, (1001.5, 1526.5), false)));
}

#[test]
fn guards_follow_the_hero_out_of_the_house_ten_ticks_apart() {
    let Some(mut s) = scene("H01_Lin_VL", &["RobinHood"]) else { return };
    let li = house_door(&s);
    set_flags(&mut s, li, [false; 4]);
    let (g, gs) = isolate_guard(&mut s);
    let j = s.ai.npcs.iter().position(|n| n.sprite != gs && n.role == Role::Guard && !s.npc_disabled(n.sprite)).unwrap();
    let (h, js) = (s.heroes()[0], s.ai.npcs[j].sprite);
    s.ai.set_locked(js, false);
    for sprite in [h, gs, js] {
        put(&mut s, sprite, li, 1);
    }
    for i in [g, j] {
        let n = &mut s.ai.npcs[i];
        (n.main, n.sub, n.until) = (main_state::SEEKING, sub::SEEKPOINT, u64::MAX);
    }
    s.ai.perception = true;
    for t in 1..=41 {
        s.step(t);
        assert_eq!(s.sprites[h].hidden, t < 11, "hero at {t}");
        assert_eq!(s.sprites[gs].hidden, t < if g < j { 31 } else { 41 }, "first guard at {t}");
        assert_eq!(s.sprites[js].hidden, t < if j < g { 31 } else { 41 }, "second guard at {t}");
    }
}

#[test]
fn officer_calls_from_inside_then_comes_out_to_instruct() {
    use crate::ai::radio::*;
    let Some(mut s) = scene("H01_Lin_VL", &["RobinHood"]) else { return };
    let li = house_door(&s);
    set_flags(&mut s, li, [false; 4]);
    let (o, os) = isolate_guard(&mut s);
    let j = s.ai.npcs.iter().position(|n| n.sprite != os && n.role == Role::Guard && !s.npc_disabled(n.sprite)).unwrap();
    let js = s.ai.npcs[j].sprite;
    s.ai.set_locked(js, false);
    s.actions.set_soldier_rank(os, 1);
    s.actions.set_soldier_rank(js, 0);
    put(&mut s, os, li, 1);
    put(&mut s, js, li, 0);
    let at = s.feet_of(js);
    let n = &mut s.ai.npcs[o];
    (n.main, n.sub, n.last_seen, n.until) = (main_state::SEEKING, sub::ARROW_JUST_WATCHING, at, 1);
    s.step(1);
    assert_eq!(s.ai.npcs[o].sub, OFFICER_WAIT_INSIDE);
    assert!(!s.ai.radio_barks.iter().any(|b| b.bark == BARK_OFFICER_CALL));
    for t in 2..=50 {
        s.step(t);
        assert_eq!(s.ai.npcs[o].sub, OFFICER_WAIT_INSIDE);
    }
    s.step(51);
    assert_eq!(s.ai.npcs[o].sub, OFFICER_LEAVING_HOUSE);
    for t in 52..=400 {
        s.step(t);
        if s.ai.npcs[o].sub == OFFICER_INSTRUCT_GROUP {
            assert!(!s.sprites[os].hidden);
            assert_eq!(s.ai.npcs[j].sub, GROUP_GET_INSTRUCTED);
            return;
        }
    }
    panic!("officer and man ended in {:x} {:x}", s.ai.npcs[o].sub, s.ai.npcs[j].sub);
}

/// Action 0x132: `0x485940` `0x47a8a0` [bin]
#[test]
fn an_outline_fades_with_the_hero_passing_a_house_door() {
    let Some(mut s) = scene("H01_Lin_VL", &["RobinHood"]) else { return };
    let h = s.heroes()[0];
    let li = house_door(&s);
    let l = s.nav.as_ref().unwrap().links[li].clone();
    for (side, to) in [(0, l.b), (1, l.a)] {
        put(&mut s, h, li, side);
        assert_eq!(s.order_move_into(&[h], to.area, to.pos, false), 1);
        let mut seen: Vec<f32> = Vec::new();
        for tk in 1..=400 {
            s.step(tk);
            seen.extend(s.sprites[h].motion.as_deref().unwrap().climb.glow_opacity());
        }
        assert!(seen.len() > 3 && seen[0] > 0.9, "side {side}: {seen:?}");
        assert!(seen.windows(2).all(|w| w[1] < w[0]) && *seen.last().unwrap() >= 0.4, "side {side}: {seen:?}");
    }
}

/// 0x4d0cf5 0x57eb80 0x491570 0x4965dd 0x57ec6d 0x57ec80 [bin]
#[test]
fn a_house_with_a_hero_in_it_fills_its_doors_and_shows_the_bodies_there() {
    use crate::highlight::Highlights;
    let Some(mut s) = scene("H03_Der_MK", &["LittleJohn", "RobinHood"]) else { return };
    let john = s.heroes().into_iter().find(|&i| s.sprites[i].label.starts_with("LittleJohn")).unwrap();
    let robin = s.heroes().into_iter().find(|&i| i != john).unwrap();
    let li = house_door(&s);
    let l = s.nav.as_ref().unwrap().links[li].clone();
    let (_, body) = isolate_guard(&mut s);
    let n = s.actions.npcs.get_mut(&body).unwrap();
    n.state = crate::actions::NpcState::KnockedOut { until: u64::MAX / 2 };
    n.ko_meter = 300;
    n.carried_by = Some(john);
    s.actions.heroes.get_mut(&john).unwrap().carrying = Some(body);
    put(&mut s, john, li, 0);
    let mut hl = Highlights::default();
    hl.select(&[john], 0);
    let flash: Vec<_> = (0..25).map(|t| hl.outline(&s, john, t).map(|o| (o * 100.0).round())).collect();
    assert_eq!((flash[0], flash[10], flash[20]), (Some(100.0), Some(70.0), None));
    hl.select(&[john], 30);
    assert_eq!(hl.outline(&s, john, 31), None, "a hero who stays selected does not flash again");
    assert_eq!(hl.fills(&s).len(), 0);

    assert_eq!(s.order_move_into(&[john], l.b.area, l.b.pos, false), 1);
    let mut faded = 0;
    for t in 40..=400 {
        s.step(t);
        assert_eq!(hl.outline(&s, body, t), hl.outline(&s, john, t), "the body fades along at {t}");
        faded += usize::from(hl.outline(&s, body, t).is_some());
    }
    assert!(faded > 3 && s.inside_building(john));
    let doors = s.nav.as_ref().unwrap().areas[l.b.area].links.len();
    assert!(doors >= 1);
    assert_eq!(hl.fills(&s).len(), doors);
    s.nav.as_mut().unwrap().links[li].trigger_active = false;
    assert_eq!(hl.fills(&s).len(), doors - 1, "an inactive door is not filled");

    // Laid down in there, the body shows as long as a hero is in the same house.
    s.actions.heroes.get_mut(&john).unwrap().carrying = None;
    s.actions.npcs.get_mut(&body).unwrap().carried_by = None;
    assert_eq!(hl.outline(&s, body, 401), Some(1.0));
    put(&mut s, robin, li, 1);
    put(&mut s, john, li, 0);
    assert_eq!(hl.outline(&s, body, 401), Some(1.0));
    put(&mut s, robin, li, 0);
    assert_eq!(hl.outline(&s, body, 401), None);
}

/// 0x4a51f3 0x486d62 [bin]
#[test]
fn only_a_character_the_cursor_acts_on_is_outlined() {
    use crate::actions::Order;
    use crate::highlight::hovered;
    use crate::ui::CursorKind;
    let Some(mut s) = scene("H01_Lin_VL", &["RobinHood"]) else { return };
    let (_, guard) = isolate_guard(&mut s);
    let f = s.feet_of(guard);
    let p = (f.0, f.1 - 20.0);
    let at = |c| hovered(&s, c, p, 0);
    assert_eq!(at(CursorKind::Attack), Some(guard));
    assert_eq!(at(CursorKind::Item(Order::ThrowPurse, true)), Some(guard));
    for c in [CursorKind::SelectHero(0), CursorKind::TargetRed, CursorKind::Item(Order::ThrowPurse, false), CursorKind::Default, CursorKind::HoverUi] {
        assert_eq!(at(c), None, "{c:?}");
    }
}

/// 0x4d0d5d..0x4d0fd1, 0x4a8670..0x4a8701, 0x4da7a0 [bin]
#[test]
fn the_zone_under_the_pointer_is_filled() {
    use crate::highlight::{Highlights, Pointed, pointed};
    use crate::ui::CursorKind;
    let Some(mut s) = scene("H02_Not_EC", &["RobinHood"]) else { return };
    let robin = s.heroes()[0];
    let fills = |s: &Scene, z| {
        let mut hl = Highlights::default();
        hl.pointed = z;
        hl.fills(s).iter().map(|f| f.colour).collect::<Vec<_>>()
    };
    let (blue, green) = ([0, 0x60, 0xd0, 0x60], [0xa5, 0xff, 0x50, 0x40]);

    // A house stands for all its doors; a character in front of the door takes the pointer.
    let li = house_door(&s);
    let nav = s.nav.as_ref().unwrap();
    let door = nav.door_of_link(li).unwrap();
    let poly = &s.door_polygons().find(|d| d.0 == door).unwrap().1.poly;
    let n = poly.len() as f32;
    let p = poly.iter().fold((0.0, 0.0), |c, v| (c.0 + f32::from(v.0) / n, c.1 + f32::from(v.1) / n));
    assert_eq!(pointed(&s, &[robin], CursorKind::Door, p), Pointed::Door(door));
    assert_eq!(pointed(&s, &[robin], CursorKind::Attack, p), Pointed::Nothing);
    let doors = nav.areas[nav.links[li].b.area].links.len();
    assert_eq!(fills(&s, Pointed::Door(door)), vec![blue; doors]);

    // A jump zone only from where he can jump into it.
    let roof = (1094., 1482.);
    assert_eq!(pointed(&s, &[robin], CursorKind::Default, roof), Pointed::Nothing);
    let bridge = nav.flat[77];
    let m = s.sprites[robin].motion.as_deref_mut().unwrap();
    (m.pos, m.area, m.layer) = ((1018., 1555.), bridge, 1);
    let jump = pointed(&s, &[robin], CursorKind::JumpUp, roof);
    assert!(matches!(jump, Pointed::Jump(_)));
    assert_eq!(fills(&s, jump), [green]);

    let all = fills(&s, Pointed::Everything);
    let jumps = s.nav.as_ref().unwrap().jump_zone_polys().count();
    assert_eq!(all.iter().filter(|&&c| c == green).count(), jumps);
    assert!(all.iter().filter(|&&c| c == blue).count() > 20);
}

/// The zone of a patch goes with its state, and a script can bar it (#254, `0x4ccd9a`) [bin].
#[test]
fn a_patch_zone_can_be_barred() {
    use crate::game::context_cursor;
    use crate::highlight::Pointed;
    use crate::ui::{CursorKind, Hud};
    let Some(gd) = test_game_data() else { return };
    let Some(mut s) = scene("S02_Lei_MP", &["RobinHood"]) else { return };
    let robin = s.heroes()[0];
    let hud = Hud::new(&gd, &crate::text::TextSystem::load(&gd).unwrap(), &s).unwrap();
    let p = (629., 611.);
    assert_eq!(s.patch_at(p), Some(5));
    for (barred, cursor) in [(false, CursorKind::Door), (true, CursorKind::Locked)] {
        s.world.patches.patches[5].flag_c = barred;
        assert_eq!(context_cursor(&s, &hud, &[robin], None, p, 0), cursor);
        assert_eq!(s.patch_goal(5).is_none(), barred);
    }
    let mut hl = crate::highlight::Highlights::default();
    hl.pointed = Pointed::Patch(5);
    assert_eq!(hl.fills(&s).len(), 1);
    s.world.patches.patches[5].active = true;
    assert_eq!((s.patch_at(p), hl.fills(&s).len()), (None, 0));
}

/// 0x4dd7ee, 0x476891, 0x43e900 [bin]
#[test]
fn targets_and_fighting_soldiers_are_outlined() {
    use crate::highlight::{Highlights, hovered};
    use crate::ui::CursorKind;
    let Some(s) = scene("Tac04_FoA_EC", &["RobinHood"]) else { return };
    let (sprite, p) = (0..s.sprites.len())
        .filter(|&i| s.sprites[i].kind == crate::scene::SpriteKind::Target && !s.sprites[i].hidden)
        .find_map(|i| {
            let pl = s.sprite_placement_at(i, 0)?;
            let (w, h, _) = s.bank.as_ref()?.decode_565(pl.bank_frame).ok()?;
            let p = ((pl.x + i32::from(w as u16) / 2) as f32, (pl.y + i32::from(h as u16) / 2) as f32);
            s.aim_target_at(crate::actions::Order::Shoot, p, 0).map(|_| (i, p))
        })
        .expect("a bow target");
    assert_eq!(hovered(&s, CursorKind::Target, p, 0), Some(sprite));
    for c in [CursorKind::TargetRed, CursorKind::Default, CursorKind::Interact] {
        assert_eq!(hovered(&s, c, p, 0), None, "{c:?}");
    }

    let Some(mut s) = scene("H01_Lin_VL", &["RobinHood"]) else { return };
    let (_, guard) = isolate_guard(&mut s);
    let mut hl = Highlights::default();
    let mark = |hl: &Highlights, s: &Scene, t| hl.outline(s, guard, t).map(|o| ((o * 100.0).round(), hl.colour(s, guard, t)));
    assert_eq!(mark(&hl, &s, 5), None);
    s.strike_flash.insert(guard, 5);
    assert_eq!([5, 15, 25].map(|t| mark(&hl, &s, t)), [Some((100.0, Some(0xffe0))), Some((70.0, Some(0xffe0))), None]);
    s.sprites[guard].anim = crate::actions::ids::PARRY_HOLD;
    assert_eq!(mark(&hl, &s, 5), Some((100.0, Some(0x03df))));
    hl.hover = Some(guard);
    assert_eq!(mark(&hl, &s, 5), Some((100.0, None)), "his own red under the cursor");
}

/// `0x4cc5c1..0x4cc698`: the climb cursor shows on the ladder only, a wall takes climbers alone. The ground beside a
/// ladder is ground, and a hero sent to a spot on it stays there.
#[test]
fn the_ladder_itself_has_the_climb_cursor() {
    use crate::game::{MovePick, behind_cursor, context_cursor, movement_pick};
    use crate::ui::{CursorKind, Hud};

    let Some(gd) = test_game_data() else { return };
    let mut s = Scene::load(&gd, "H03_Der_MK").unwrap();
    let hud = Hud::new(&gd, &crate::text::TextSystem::load(&gd).unwrap(), &s).unwrap();
    let robin = s.start_hero().unwrap();
    let nav = s.nav.as_ref().unwrap();
    let l = nav.links.iter().find(|l| l.a.pos == (572., 2360.)).unwrap().clone();
    let (foot, rung) = ((598., 2489.), (590., 2461.));
    assert_eq!(nav.locate(rung, None), Some(l.b.area));
    let cur = |s: &Scene, p| context_cursor(s, &hud, &[robin], None, p, 0);
    assert_eq!(cur(&s, rung), CursorKind::Climb);
    assert_eq!(cur(&s, foot), CursorKind::Default);
    assert_eq!(movement_pick(&s, &[robin], l.a.pos), MovePick::Ground);
    let behind = |s: &Scene, p| behind_cursor(s, &[robin], p, cur(s, p));
    assert_eq!((behind(&s, foot).cur_id(), behind(&s, (1., 1.)).cur_id()), (0x1c, 0x1d));
    let area = nav.locate(foot, None).unwrap();
    place_at(&mut s, robin, foot, area, 0);
    assert_eq!(s.order_move(&[robin], rung, false), 1);
    for t in 0..200 {
        s.step(t);
    }
    let m = s.sprites[robin].motion.as_deref().unwrap();
    assert_eq!((m.area, m.path.is_empty()), (Some(l.b.area), true));
}

/// `0x561040`: a walker goes round whoever stands in his way and still gets to his goal.
#[test]
fn a_walker_steps_around_a_standing_man() {
    let Some(gd) = test_game_data() else { return };
    let mut s = Scene::load(&gd, "H03_Der_MK").unwrap();
    s.timeless = true;
    let heroes = s.heroes();
    let (walker, other) = (heroes[0], heroes[1]);
    let from = (598.0, 2520.0);
    let nav = s.nav.as_ref().unwrap();
    let area = nav.locate(from, None).unwrap();
    let a = &nav.areas[area];
    let to = [(1.0f32, 0.0f32), (0.0, 1.0), (0.7, 0.7), (-0.7, 0.7), (-1.0, 0.0)].iter()
        .map(|d| (from.0 + d.0 * 160.0, from.1 + d.1 * 160.0))
        .find(|&q| a.segment_free(from, q, (30.0, 30.0)))
        .unwrap();
    let mid = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
    for i in s.actions.heroes.keys().chain(s.actions.npcs.keys()).copied().collect::<Vec<_>>() {
        s.sprites[i].hidden |= i != walker && i != other;
    }
    place_at(&mut s, walker, from, area, 0);
    place_at(&mut s, other, mid, area, 0);
    assert_eq!(s.order_move(&[walker], to, false), 1);
    let mut nearest = f32::MAX;
    for t in 0..400 {
        s.step(t);
        let p = s.sprites[walker].motion.as_deref().unwrap().pos;
        nearest = nearest.min((p.0 - mid.0).hypot(p.1 - mid.1));
    }
    let m = s.sprites[walker].motion.as_deref().unwrap();
    assert!((7.0..20.0).contains(&nearest), "passed him at {nearest}");
    assert!(!m.is_moving() && (m.pos.0 - to.0).hypot(m.pos.1 - to.1) < 1.0, "{:?} instead of {to:?}", m.pos);

    // `0x560673`: somebody on the end of the walk: he stops beside him.
    assert_eq!(s.order_move(&[walker], mid, false), 1);
    for t in 400..800 {
        s.step(t);
    }
    let m = s.sprites[walker].motion.as_deref().unwrap();
    let gap = (m.pos.0 - mid.0).hypot(m.pos.1 - mid.1);
    assert!(!m.is_moving() && (4.0..16.0).contains(&gap), "stopped {gap} from him");
}

/// A frameless passage runs behind the rock at the third crossroads: the pointer on the rock's top means the rock.
#[test]
fn a_rock_over_a_passage_is_no_door() {
    use crate::game::{MovePick, movement_pick};

    let Some(gd) = test_game_data() else { return };
    let mut s = Scene::load(&gd, "Tac03_FoC_MP").unwrap();
    let h = s.heroes()[0];
    let nav = s.nav.as_ref().unwrap();
    let (area, at) = nav.resolve((100., 500.), Some(0), 48).unwrap();
    let m = s.sprites[h].motion.as_deref_mut().unwrap();
    (m.pos, m.area, m.layer) = (at, Some(area), 0);
    for p in [(128., 474.), (122., 478.), (130., 466.)] {
        assert!(matches!(movement_pick(&s, &[h], p), MovePick::Landing(_)), "{p:?}: {:?}", movement_pick(&s, &[h], p));
    }
}

#[test]
fn h04_secret_door_completes_clue_only_on_emergence() {
    use crate::script::{ScriptRuntime, UiEvent};

    let Some(gd) = test_game_data() else { return };
    let mut s = scene("H04_Lei_VL", &["RobinHood"]).unwrap();
    let mut rt = ScriptRuntime::load(&gd, &s).unwrap().unwrap();
    rt.popup_auto_close = Some(1);
    rt.start(&s);
    rt.apply(&mut s);
    for t in 1..=10 {
        s.step(t);
        rt.tick(&mut s);
        rt.apply(&mut s);
    }
    let clue = |rt: &ScriptRuntime| rt.host.objectives.iter().find(|o| o.text == 7).unwrap().done;
    assert!(!clue(&rt));
    let robin = s.heroes()[0];
    let nav = s.nav.as_ref().unwrap();
    let house = nav.door_links[25].unwrap();
    let vestry = nav.door_links[26].unwrap();
    let start = nav.links[house].a;
    let end = nav.links[vestry].a;
    let layer = nav.areas[start.area].layer;
    place_at(&mut s, robin, start.pos, start.area, layer);
    assert_eq!(s.order_through_door(&[robin], house, true), 1);
    let mut inside = false;
    for t in 11..=400 {
        s.step(t);
        rt.tick(&mut s);
        rt.apply(&mut s);
        let m = s.sprites[robin].motion.as_deref().unwrap();
        inside |= m.climb.inside;
        if !inside || m.climb.inside {
            assert!(!clue(&rt));
        } else {
            assert_eq!(m.area, Some(end.area));
            assert!(clue(&rt));
            break;
        }
    }
    assert!(clue(&rt));
    assert_eq!(rt.take_ui_events().iter().filter(|e| matches!(e, UiEvent::ObjectiveDone { text: 7 })).count(), 1);
}
