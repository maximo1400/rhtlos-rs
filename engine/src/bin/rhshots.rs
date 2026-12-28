//! Before/after screenshots for the FACE occlusion, tint and shadow work (`notes/rendering.md`).
//!
//! `rhshots OUT_DIR MISSION[@X,Y]... [--data DIR] [--zoom Z] [--size WxH] [--time S] [--hd PACK_ROOT] [--remade]`
//! (`@X,Y` = view centre; `--hd` also writes `<mission>_hd.png` with the HD packs, `--remade`
//! `<mission>_remade.png` with the remade textures, and the HD characters if `--hd` is given; both
//! `<mission>_hd_remade.png`).
//!
//! `--map`: the whole map in one picture (zoom 1 unless given), only as the original and with what `--hd` and `--remade`
//! ask for, and `<mission>_sprites.txt`, its scenery: place, size, bank frame and whether the remade art has it.
//!
//! `--script` plays the mission with its script instead, as the game loop does, and writes
//! `<mission>_<x>_<y>_t<S>.png` at every `--time S` (comma-separated seconds; with the HD characters if `--hd` is given). Events, applied at second `T`:
//! `--use HERO:TARGET@T` (hero label prefix walks up to and uses the `BOOM` target whose script starts with
//! `TARGET`), `--put WHO:X,Y@T` (script actor index or sprite label prefix placed at a point), `--walk WHO:X,Y@T`
//! (the actor walks straight there at 2 px/tick), `--order WHO[+WHO...]:X,Y@T` / `--order-run ...` (heroes sent
//! there as by a click). `MISSION@WHO` centres on a character, `MISSION@camera` on the script camera at the scripted
//! zoom. `--time A-B/N` = N stills from A to B; `--log` prints feet, animation and height of the ordered heroes.
//! `--select WHO[+WHO...]@T` selects heroes (as in the game, they flash), `--carry HERO:BODY@T` puts a body on a hero's
//! shoulder, `--drop HERO@T` lays it down, `--hover WHO` outlines a character as if under the cursor,
//! `--pointer X,Y` puts the mouse there (`--bow`: with the bow armed; `--behind`: with "Go behind house" held),
//! (its cursor is drawn there),
//! `--global N=VALUE@T` sets a script global, `--cutaway N@T` opens a cutaway, `--kill HERO@T` strikes a hero dead, `--attack HERO:SOLDIER@T` draws the sword on a soldier, `--apple SOLDIER@T` marks
//! him as hit by an apple, `--no-background` turns "Background animations" off.
//! `--walk-from X,Y` runs the mission to --time, places Robin (or the starting hero) and draws the Tab
//! overlay. Add `--cursor X,Y` to show the context cursor or `--unlock` to clear door locks.
//! `--save FILE` starts the scripted run from a mission save (seconds count from there); `--areas` draws the walk
//! areas on its stills and lists the characters.
//! `--cones` draws the enemy view cones on every still.
//! `--patch N` opens a cutaway.
//!
//! For each mission it finds the character whose sprite loses the most pixels to FACE masks,
//! centres the view on it and writes `<mission>_before.png` (occlusion, tint and shadow blend off,
//! the round-2 look), `<mission>_after.png` and `<mission>_strong.png` (stronger shadows),
//! plus `<mission>_outline.png` (silhouette option on).

#[path = "support/png.rs"]
mod png;

use anyhow::{Context, Result, bail};
use rhviewer::formats::bank::SpriteBank;
use rhviewer::formats::{KEY_TRANSPARENT, KEY_TRANSPARENT_ALT};
use rhviewer::gamedata::GameData;
use rhviewer::occlusion::{self, DecodedMask};
use rhviewer::render::{Camera, DrawOptions, SceneRenderer};
use rhviewer::scene::{Scene, SpriteKind, TICK_SECONDS};
use sdl3::pixels::PixelFormat;
use sdl3::render::Canvas;
use sdl3::surface::Surface;
use png::write_png;
use rhviewer::actions::Order;
use rhviewer::highlight::Pointed;
use rhviewer::script::ScriptRuntime;
use rhviewer::text::TextSystem;
use rhviewer::ui::{Ui, UiTextures};
use std::path::PathBuf;

/// A `--script` event: what happens at which second.
enum Event {
    Use { hero: String, target: String },
    Put { who: String, at: (f32, f32) },
    Walk { who: String, to: (f32, f32) },
    Order { who: String, to: (f32, f32), run: bool },
    Select { who: String },
    Carry { hero: String, body: String },
    Drop { hero: String },
    Kill { hero: String },
    Global { n: usize, value: i32 },
    Cutaway { patch: usize },
    Attack { hero: String, soldier: String },
    Apple { soldier: String },
}

/// How `--script` draws its stills.
struct Stills {
    zoom: f32,
    size: (u32, u32),
    log: bool,
    hover: Option<String>,
    /// The mouse on the map, the action armed and "Go behind house" held.
    pointer: Option<(f32, f32)>,
    armed: Option<Order>,
    behind: bool,
    background: bool,
    /// A mission save to start from.
    save: Option<PathBuf>,
    /// Draw the walk areas, and list the characters at every still.
    areas: bool,
    remade: bool,
    /// Draw the HD characters of this pack.
    hd: Option<PathBuf>,
}

fn parse_event(kind: &str, v: &str) -> Result<(f64, Event)> {
    let (what, t) = v.rsplit_once('@').context("event: ...@SECONDS")?;
    let time = || t.parse::<f64>().context("event time");
    match kind {
        "--select" => return Ok((time()?, Event::Select { who: what.into() })),
        "--global" => {
            let (n, v) = what.split_once('=').context("--global N=VALUE@T")?;
            return Ok((time()?, Event::Global { n: n.parse()?, value: v.parse()? }));
        }
        "--cutaway" => return Ok((time()?, Event::Cutaway { patch: what.parse()? })),
        "--kill" => return Ok((time()?, Event::Kill { hero: what.into() })),
        "--apple" => return Ok((time()?, Event::Apple { soldier: what.into() })),
        "--drop" => return Ok((time()?, Event::Drop { hero: what.into() })),
        _ => {}
    }
    let (who, rest) = what.split_once(':').context("event: WHO:...")?;
    let point = || -> Result<(f32, f32)> {
        let (x, y) = rest.split_once(',').context("X,Y")?;
        Ok((x.parse()?, y.parse()?))
    };
    let ev = match kind {
        "--use" => Event::Use { hero: who.into(), target: rest.into() },
        "--carry" => Event::Carry { hero: who.into(), body: rest.into() },
        "--attack" => Event::Attack { hero: who.into(), soldier: rest.into() },
        "--put" => Event::Put { who: who.into(), at: point()? },
        "--order" | "--order-run" => Event::Order { who: who.into(), to: point()?, run: kind == "--order-run" },
        _ => Event::Walk { who: who.into(), to: point()? },
    };
    Ok((t.parse()?, ev))
}

/// `S,S,...` or `A-B/N`.
fn parse_times(v: &str) -> Result<Vec<f64>> {
    let Some((range, n)) = v.split_once('/') else {
        return Ok(v.split(',').map(str::parse).collect::<Result<_, _>>()?);
    };
    let (a, b) = range.split_once('-').context("--time A-B/N")?;
    let (a, b, n) = (a.parse::<f64>()?, b.parse::<f64>()?, n.parse::<u32>()?.max(2));
    Ok((0..n).map(|k| ((a + (b - a) * f64::from(k) / f64::from(n - 1)) * 100.0).round() / 100.0).collect())
}

fn coords(s: &str) -> Result<(f32, f32)> {
    let (x, y) = s.split_once(',').context("expected X,Y")?;
    Ok((x.parse()?, y.parse()?))
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let (mut data, mut zoom, mut size, mut time) = (PathBuf::from("../game"), 2.0f32, (960u32, 600u32), 1.3f64);
    let mut pos = Vec::new();
    let (mut walk, mut cursor, mut patch) = (None, None, None);
    let mut unlock = false;
    let mut cones = false;
    let mut hd: Option<PathBuf> = None;
    let mut remade = false;
    let mut whole = false;
    let (mut hover, mut background, mut save, mut areas) = (None, true, None, false);
    let (mut pointer, mut armed, mut behind) = (None, None, false);
    let (mut script, mut log, mut times, mut events) = (false, false, Vec::new(), Vec::new());
    while let Some(a) = args.next() {
        let mut val = || args.next().context("missing value");
        match a.as_str() {
            "--walk-from" => walk = Some(coords(&val()?)?),
            "--cursor" => cursor = Some(coords(&val()?)?),
            "--unlock" => unlock = true,
            "--cones" => cones = true,
            "--map" => whole = true,
            "--patch" => patch = Some(val()?.parse::<usize>()?),
            "--data" => data = val()?.into(),
            "--zoom" => zoom = val()?.parse()?,
            "--time" => {
                times = parse_times(&val()?)?;
                time = times[0];
            }
            "--script" => script = true,
            "--save" => save = Some(val()?.into()),
            "--areas" => areas = true,
            "--log" => log = true,
            "--hover" => hover = Some(val()?),
            "--pointer" => pointer = Some(coords(&val()?)?),
            "--bow" => armed = Some(Order::Shoot),
            "--behind" => behind = true,
            "--no-background" => background = false,
            "--use" | "--put" | "--walk" | "--order" | "--order-run" | "--select" | "--carry" | "--drop" | "--global" | "--cutaway" | "--kill" | "--attack" | "--apple" => {
                let v = val()?;
                events.push(parse_event(&a, &v)?);
            }
            "--remade" => remade = true,
            "--hd" => hd = Some(val()?.into()),
            "--size" => {
                let v = val()?;
                let (w, h) = v.split_once('x').context("--size WxH")?;
                size = (w.parse()?, h.parse()?);
            }
            _ => pos.push(a),
        }
    }
    if pos.len() < 2 {
        bail!("usage: rhshots OUT_DIR MISSION... [--data DIR] [--zoom Z] [--size WxH] [--time S] [--hd PACK_ROOT]");
    }
    let out = PathBuf::from(pos.remove(0));
    std::fs::create_dir_all(&out)?;
    let gd = GameData::new(data)?;
    let bank = SpriteBank::open_game(&gd)?;
    if script {
        return scripted(&gd, &bank, &out, &pos, &times, &events, &Stills { zoom, size, log, hover, pointer, armed, behind, background, save, areas, remade, hd });
    }
    let sys = cursor.map(|_| rhviewer::text::TextSystem::load(&gd)).transpose()?;
    let tick = (time / TICK_SECONDS) as u64;
    let fraction = (time / TICK_SECONDS).fract() as f32;
    for arg in &pos {
        // MISSION or MISSION@X,Y (explicit view centre).
        let (m, at) = match arg.split_once('@') {
            Some((m, xy)) => (m, Some(coords(xy)?)),
            None => (arg.as_str(), None),
        };
        let mut scene = Scene::load(&gd, m)?;
        if walk.is_some() && let Some(mut rt) = rhviewer::script::ScriptRuntime::load(&gd, &scene)? {
            rt.start(&scene);
            rt.apply(&mut scene);
            for t in 1..=tick {
                rt.step_scene(&mut scene, t);
                rt.tick(&mut scene);
                rt.apply(&mut scene);
            }
        }
        if unlock {
            scene.world.patches.unlock_all(scene.nav.as_mut());
        }
        if let Some(i) = patch {
            scene.activate_patch(i, 0).context("unknown patch")?;
        }
        let mut selected = Vec::new();
        if walk.is_some() || cursor.is_some() {
            let h = scene.heroes().into_iter().find(|&i| scene.sprites[i].label.starts_with("RobinHood"))
                .or_else(|| scene.start_hero()).context("no hero")?;
            selected.push(h);
            if let Some(p) = walk {
                let nav = scene.nav.as_ref().context("no navmesh")?;
                let (a, pos) = nav.resolve(p, None, 16).context("off mesh")?;
                let sp = &mut scene.sprites[h];
                let anchor = sp.object().anchor;
                let motion = sp.motion.as_mut().context("no mover")?;
                (motion.area, motion.layer, motion.pos) = (Some(a), nav.areas[a].layer, pos);
                motion.path.clear();
                motion.next = 0;
                sp.pos = motion.feet();
                sp.sort_y = sp.pos.1;
                sp.origin = (sp.pos.0 - anchor.0 as i32, sp.pos.1 - anchor.1 as i32);
            }
        }
        let masks: Vec<Option<DecodedMask>> = scene.level.masks.iter().map(|m| DecodedMask::new(m).ok()).collect();
        // Most-occluded character at this tick.
        let mut best: Option<(usize, (i32, i32), String)> = None;
        for s in scene.sprites.iter().filter(|s| matches!(s.kind, SpriteKind::Hero | SpriteKind::Actor)) {
            let Some(p) = s.placement_at(tick) else { continue };
            let Ok((w, h, mut px)) = bank.decode_565(p.bank_frame) else { continue };
            let layer = layer_of(&scene, s.pos);
            let feet = s.walk_state(tick).map_or(s.pos, |w| w.pos);
            let frame = (p.x, p.y, w as i32, h as i32);
            let hit = occlusion::masks_hiding(&scene.level, layer, frame, (feet.0 as f32, feet.1 as f32));
            let opaque = |px: &[u16]| px.iter().filter(|&&c| c != KEY_TRANSPARENT && c != KEY_TRANSPARENT_ALT).count();
            let before = opaque(&px);
            for dm in hit.iter().filter_map(|&i| masks[i].as_ref()) {
                occlusion::apply_mask(&mut px, w as i32, h as i32, p.x, p.y, dm, None);
            }
            let lost = before - opaque(&px);
            if std::env::var_os("RHSHOTS_DEBUG").is_some() && lost > 0 {
                eprintln!("  {} pos {:?} frame {} at {},{} {}x{} layer {layer} lost {lost}/{before} masks {hit:?}", s.label, s.pos, p.bank_frame, p.x, p.y, w, h);
            }
            // Prefer partly hidden characters (both the occluded and the visible part show).
            let partial = lost * 10 >= before && lost * 10 <= before * 8;
            if partial && best.as_ref().is_none_or(|b| lost > b.0) {
                best = Some((lost, s.pos, s.label.clone()));
            }
        }
        let (focus, what) = match (at, &best) {
            (Some(f), _) => (f, "explicit centre".to_string()),
            (None, best) => match best {
            Some((lost, pos, label)) => ((pos.0 as f32, pos.1 as f32 - 40.0), format!("{label}: {lost} px hidden")),
            None => {
                let f = scene.default_focus();
                ((f.0 as f32, f.1 as f32), "no occluded character".to_string())
            }
            },
        };
        let chars: Vec<_> = scene.sprites.iter().filter(|s| matches!(s.kind, SpriteKind::Hero | SpriteKind::Actor)).collect();
        let lit = chars
            .iter()
            .filter(|s| {
                let p = (s.pos.0 as f32, s.pos.1 as f32);
                occlusion::in_lit_zone(&scene.level, scene.mission.mode, layer_of(&scene, s.pos), p)
            })
            .count();
        eprintln!(
            "{m}: mode {:#x}, {what}, centre {:.0},{:.0}; {} characters, {lit} in lit (DARK) zones",
            scene.mission.mode,
            focus.0,
            focus.1,
            chars.len()
        );
        let (map_w, map_h) = (scene.backdrop.width, scene.backdrop.height);
        let (focus, size) = if whole {
            ((map_w as f32 / 2., map_h as f32 / 2.), ((map_w as f32 * zoom) as u32, (map_h as f32 * zoom) as u32))
        } else {
            (focus, size)
        };
        let cam = Camera::centered_on(focus, size, zoom);
        let mut variants = vec![("before", false, false), ("after", true, false), ("strong", true, false), ("outline", true, true)];
        if whole {
            variants.retain(|v| v.0 == "after");
        }
        if hd.is_some() {
            variants.push(("hd", true, false));
        }
        if remade {
            variants.push(("remade", true, false));
        }
        if remade && hd.is_some() {
            variants.push(("hd_remade", true, false));
        }
        for (suffix, on, outline) in variants {
            let surface = Surface::new(size.0, size.1, PixelFormat::RGBA32)?;
            let mut canvas = Canvas::from_surface(surface)?;
            let creator = canvas.texture_creator();
            let mut r = SceneRenderer::new(&creator, &bank, &scene)?;
            r.scenery_fraction = fraction;
            r.occlusion = on;
            r.lighting = on;
            r.stronger_shadows = suffix == "strong";
            r.outlines = outline;
            let remade = suffix.ends_with("remade");
            r.occluded_outlines = outline || remade;
            r.set_remade_art(remade, &scene);
            if suffix.starts_with("hd") || remade && hd.is_some() {
                r.set_hd_characters(true, hd.as_deref());
            }
            if suffix.starts_with("hd") {
                eprintln!("  {}", r.set_hd_backgrounds(true, hd.as_deref()));
                let t = std::time::Instant::now();
                let n = r.preload_hd();
                if let Some((up, all, bytes)) = r.hd_stats() {
                    eprintln!("  HD: {n} tiles loaded in {:.2} s ({up}/{all}, {:.0} MB of textures)", t.elapsed().as_secs_f64(), bytes as f64 / 1048576.0);
                }
            }
            r.draw(&mut canvas, &scene, &cam, tick, DrawOptions::default())?;
            if whole && remade && !suffix.starts_with("hd") {
                let mut list = String::new();
                for (i, s) in scene.sprites.iter().enumerate().filter(|(_, s)| !matches!(s.kind, SpriteKind::Hero | SpriteKind::Actor)) {
                    let Some(p) = scene.sprite_placement_at(i, tick) else { continue };
                    let Ok((w, h, _)) = bank.decode_565(p.bank_frame) else { continue };
                    let n = s.group().frames.len();
                    let new = if r.is_remade(p.bank_frame) { "new" } else { "old" };
                    list += &format!("{new} {i} {} at {},{} {w}x{h} frame {} of {n}{}\n", s.label, p.x, p.y, p.bank_frame, if s.hidden { " hidden" } else { "" });
                }
                std::fs::write(out.join(format!("{m}_sprites.txt")), list)?;
            }
            if cones {
                rhviewer::ai::overlay::draw_with_alpha(&mut canvas, &scene, &scene.ai, &cam, true, false)?;
            }
            if walk.is_some() {
                rhviewer::render::draw_accessible_overlay(&mut canvas, &scene, &cam, &selected)?;
            }
            if let (Some(p), Some(sys)) = (cursor, sys.as_ref()) {
                use rhviewer::ui::{Hud, Ui, UiTextures};
                let hud = Hud::new(&gd, sys, &scene)?;
                let kind = rhviewer::game::context_cursor(&scene, &hud, &selected, None, p, tick);
                let at = cam.to_screen(p.0, p.1);
                eprintln!("  cursor at {p:?}: {kind:?} ({:#x})", kind.cur_id());
                let mut ui = Ui { canvas: &mut canvas, tex: &mut UiTextures::new(&creator), sys };
                ui.cursor(kind.cur_id(), at.x as i32, at.y as i32, tick)?;
            }
            let shot = canvas.read_pixels(None)?.convert_format(PixelFormat::RGBA32)?;
            write_png(&out.join(match at { Some((x, y)) => format!("{m}_{x}_{y}_{suffix}.png"), None => format!("{m}_{suffix}.png") }), &shot)?;
        }
    }
    Ok(())
}

fn layer_of(scene: &Scene, pos: (i32, i32)) -> u16 {
    scene
        .mission
        .heroes
        .iter()
        .find(|h| (h.x as i32, h.y as i32) == pos)
        .map(|h| h.layer)
        .or_else(|| scene.actors.iter().find(|a| (a.x as i32, a.y as i32) == pos).map(|a| a.layer))
        .unwrap_or(0)
}

/// `--script`: the mission played with its script (scene step, then script tick, as in the game loop).
#[allow(clippy::too_many_arguments)]
fn scripted(
    gd: &GameData,
    bank: &SpriteBank,
    out: &std::path::Path,
    missions: &[String],
    times: &[f64],
    events: &[(f64, Event)],
    &Stills { zoom, size, log, ref hover, pointer, armed, behind, background, ref save, areas, remade, ref hd }: &Stills,
) -> Result<()> {
    let ticks = |s: f64| (s / TICK_SECONDS).round() as u64;
    let last = times.iter().copied().fold(0.0, f64::max);
    let sys = TextSystem::load(gd)?;
    for arg in missions {
        let (m, at) = arg.split_once('@').context("--script needs MISSION@X,Y")?;
        let fixed = coords(at).ok();
        let name = at.replace(',', "_");
        let saved = save.as_deref().map(rhviewer::save::load_mission_from).transpose()?;
        let mut scene = match &saved {
            Some(d) => Scene::load_with_team(gd, m, d.team_for_load())?,
            None => Scene::load(gd, m)?,
        };
        scene.background_animations = background;
        let mut highlights = rhviewer::highlight::Highlights::default();
        let mut selected = Vec::new();
        let mut rt = ScriptRuntime::load(gd, &scene)?.context("mission has no script")?;
        rt.popup_auto_close = Some(5);
        rt.host.hq.in_hq = m.eq_ignore_ascii_case("Sherwood");
        let mut before = 0;
        if let Some(d) = &saved {
            rhviewer::reinforce::restore(&d.reinforce, &mut scene, Some(&mut rt), gd)?;
            let st = d.restore(&mut scene, Some(&mut rt))?;
            (before, selected) = (st.sim_tick, st.selected_heroes);
        } else {
            rt.start(&scene);
            rt.apply(&mut scene);
        }
        for t in before + 1..=before + ticks(last) {
            let ticks = |s: f64| before + ticks(s);
            for (_, ev) in events.iter().filter(|(s, _)| ticks(*s) == t) {
                match ev {
                    Event::Select { who } => selected = who.split('+').map(|w| Ok(resolve(&scene, &rt, w)?.1)).collect::<Result<_>>()?,
                    _ => apply_event(&mut scene, &mut rt, ev)?,
                }
            }
            highlights.select(&selected, t);
            rhviewer::script::runtime::step_scene(&mut scene, Some(&mut rt), t);
            rt.tick(&mut scene);
            rt.apply(&mut scene);
            for e in rt.errors.drain(..) {
                eprintln!("script error: {e}");
            }
            if log {
                for (_, ev) in events {
                    let Event::Order { who, .. } = ev else { continue };
                    for w in who.split('+') {
                        let i = resolve(&scene, &rt, w)?.1;
                        let m = scene.sprites[i].motion.as_deref().context("does not move")?;
                        let z = scene.foot3(i).2;
                        println!("t{t} {w} {:.1},{:.1} anim {} frame {} area {:?} z {z:.0}", m.pos.0, m.pos.1, m.anim, m.frame, m.area);
                    }
                }
            }
            if let Some(&s) = times.iter().find(|&&s| ticks(s) == t) {
                let focus = match fixed {
                    Some(p) => p,
                    None if at == "camera" => rt.camera_focus().unwrap_or_else(|| { let f = scene.default_focus(); (f.0 as f32, f.1 as f32) }),
                    None => scene.feet_of(resolve(&scene, &rt, at)?.1),
                };
                let scripted = rt.host.camera.zoom.filter(|_| at == "camera").unwrap_or(1.0);
                let cam = Camera::centered_on(focus, size, zoom * scripted);
                let surface = Surface::new(size.0, size.1, PixelFormat::RGBA32)?;
                let mut canvas = Canvas::from_surface(surface)?;
                let creator = canvas.texture_creator();
                let mut r = SceneRenderer::new(&creator, bank, &scene)?;
                r.set_mark_art(&sys.default_res)?;
                r.occluded_outlines = remade;
                r.set_remade_art(remade, &scene);
                if hd.is_some() {
                    r.set_hd_characters(true, hd.as_deref());
                }
                highlights.hover = hover.as_ref().map(|w| resolve(&scene, &rt, w)).transpose()?.map(|x| x.1);
                highlights.pointed = if behind { Pointed::Everything } else { Pointed::Nothing };
                let mut shown = None;
                if let Some(p) = pointer {
                    let hud = rhviewer::ui::Hud::new(gd, &sys, &scene)?;
                    let cursor = rhviewer::game::context_cursor(&scene, &hud, &selected, armed, p, t);
                    highlights.hover = rhviewer::highlight::hovered(&scene, cursor, p, t);
                    highlights.boost = (cursor == rhviewer::ui::CursorKind::JumpUp).then(|| scene.boost_spot(&selected, p)).flatten();
                    if !behind && armed.is_none() {
                        highlights.pointed = rhviewer::highlight::pointed(&scene, &selected, cursor, p);
                    }
                    shown = Some((p, if behind { rhviewer::game::behind_cursor(&scene, &selected, p, cursor) } else { cursor }));
                    if let Some((h, v)) = rhviewer::game::shoot_walk_pair(&scene, &selected, armed, p, t) {
                        eprintln!("  t{t} bow {:?} -> {:?}: in range {}, walks to {:?}", scene.foot3(h), scene.foot3(v),
                            scene.target_in_bow_range(h, v), scene.shoot_walk_stop(h, v));
                    }
                    eprintln!("  t{t} pointer {p:?}: {cursor:?}, {:?}, outline {:?}", highlights.pointed, highlights.hover);
                }
                r.highlights = highlights.clone();
                let mut ui = Ui { canvas: &mut canvas, tex: &mut UiTextures::new(&creator), sys: &sys };
                rhviewer::render::draw_scene(&mut r, &mut ui, &scene, Some(&rt), &cam, t, DrawOptions::default())?;
                if areas {
                    rhviewer::render::draw_accessible_overlay(ui.canvas, &scene, &cam, &selected)?;
                    for (i, s) in scene.sprites.iter().enumerate() {
                        let Some(m) = s.motion.as_deref() else { continue };
                        println!("t{t} {i} e{:?} {} {:.0},{:.0} area {:?} layer {} anim {}{}{}", rt.host.world.entity_of_sprite(i), s.label, m.pos.0, m.pos.1,
                            m.area, m.layer, m.anim, if s.hidden { " hidden" } else { "" }, if scene.npc_disabled(i) { " off" } else { "" });
                        if let Some(n) = scene.ai.npcs.iter().find(|n| n.sprite == i) {
                            println!("    ai {:#x}/{:#x} until {} goal {:?} target {:?} lost {} fails {} next {}/{}", n.main, n.sub, n.until as i64, n.goal, n.target, n.lost, n.fails, m.next, m.path.len());
                        }
                    }
                }
                if let Some((p, kind)) = shown {
                    let at = cam.to_screen(p.0, p.1);
                    eprintln!("  cursor {kind:?} ({:#x})", kind.cur_id());
                    ui.cursor(kind.cur_id(), at.x as i32, at.y as i32, t)?;
                }
                let shot = canvas.read_pixels(None)?.convert_format(PixelFormat::RGBA32)?;
                write_png(&out.join(format!("{m}_{name}_t{s:06.2}.png")), &shot)?;
            }
        }
    }
    Ok(())
}

fn apply_event(scene: &mut Scene, rt: &mut ScriptRuntime, ev: &Event) -> Result<()> {
    match ev {
        Event::Use { hero, target } => {
            let h = scene.heroes().into_iter().find(|&h| scene.sprites[h].label.starts_with(hero.as_str())).context("no such hero")?;
            let targets = &scene.world.targets.targets;
            let ti = targets.iter().position(|t| t.script.as_deref().is_some_and(|n| n.starts_with(target.as_str()))).context("no such target")?;
            let kind = scene.target_interact_kind(h, ti).context("the hero cannot use this target")?;
            let ok = scene.order_interact_target(h, ti, kind);
            eprintln!("{}: {kind:?} {target}: {ok}", scene.sprites[h].label);
        }
        Event::Put { who, at } => {
            let (entity, s) = resolve(scene, rt, who)?;
            if let Some(e) = entity.map(|e| &mut rt.host.world.entities[e]) {
                (e.pos, e.moving) = (*at, None);
            }
            let nav = scene.nav.as_ref().context("no nav mesh")?;
            let area = nav.locate(*at, None);
            let layer = area.map_or(0, |a| nav.areas[a].layer);
            let sp = &mut scene.sprites[s];
            let anchor = sp.object().anchor;
            let m = sp.motion.as_deref_mut().context("does not move")?;
            (m.pos, m.area, m.layer, m.next) = (*at, area, layer, 0);
            m.path.clear();
            sp.pos = m.feet();
            sp.origin = (sp.pos.0 - anchor.0 as i32, sp.pos.1 - anchor.1 as i32);
        }
        Event::Order { who, to, run } => {
            let heroes = who.split('+').map(|w| Ok(resolve(scene, rt, w)?.1)).collect::<Result<Vec<_>>>()?;
            let going = match scene.door_at(*to) {
                Some(link) => scene.order_through_door(&heroes, link, *run),
                None => scene.order_move(&heroes, *to, *run),
            };
            eprintln!("{who} to {to:?}: {going} on the way");
        }
        Event::Select { .. } => {}
        Event::Cutaway { patch } => { scene.activate_patch(*patch, 0).context("unknown patch")?; }
        Event::Global { n, value } => rt.host.globals[*n] = *value,
        Event::Carry { hero, body } => {
            let (h, b) = (resolve(scene, rt, hero)?.1, resolve(scene, rt, body)?.1);
            let n = scene.actions.npcs.get_mut(&b).context("no such body")?;
            n.state = rhviewer::actions::NpcState::KnockedOut { until: u64::MAX / 2 };
            n.ko_meter = 300;
            n.carried_by = Some(h);
            scene.actions.heroes.get_mut(&h).context("no such hero")?.carrying = Some(b);
        }
        Event::Kill { hero } => {
            let h = resolve(scene, rt, hero)?.1;
            scene.on_hero_hit(h, None, rhviewer::actions::Hit { health: 1000, ko: 0 });
        }
        Event::Attack { hero, soldier } => {
            let (h, g) = (resolve(scene, rt, hero)?.1, resolve(scene, rt, soldier)?.1);
            eprintln!("{hero} attacks {soldier}: {:?}", scene.order_action(h, Order::Sword, g));
        }
        Event::Apple { soldier } => {
            let g = resolve(scene, rt, soldier)?.1;
            scene.actions.npcs.get_mut(&g).context("no such soldier")?.apple_until = u64::MAX;
        }
        Event::Drop { hero } => {
            let h = resolve(scene, rt, hero)?.1;
            eprintln!("{hero} drops: {:?}", scene.order_drop(h));
        }
        Event::Walk { who, to } => {
            use rhviewer::script::world::{Arrival, Movement};
            let e = resolve(scene, rt, who)?.0.context("not a script actor")?;
            let mv = Movement { speed: 2.0, anim: 0, ..Movement::new(*to, 0, Arrival::Stand) };
            rt.host.world.entities[e].moving = Some(mv);
        }
    }
    Ok(())
}

/// `(script entity, sprite)` of a script actor index or a sprite label prefix.
fn resolve(scene: &Scene, rt: &ScriptRuntime, who: &str) -> Result<(Option<usize>, usize)> {
    let world = &rt.host.world;
    if let Ok(e) = who.parse::<usize>() {
        return Ok((Some(e), world.entities.get(e).and_then(|e| e.sprite).context("actor without a sprite")?));
    }
    let s = scene.sprites.iter().position(|s| s.motion.is_some() && s.label.starts_with(who)).with_context(|| {
        let all: Vec<_> = scene.sprites.iter().filter(|s| s.motion.is_some()).map(|s| s.label.as_str()).collect();
        format!("no sprite {who}, only {all:?}")
    })?;
    Ok((world.entity_of_sprite(s), s))
}
