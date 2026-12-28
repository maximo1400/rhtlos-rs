//! `rhviewer` — Robin Hood: The Legend of Sherwood. Main menu, campaign, missions with HUD, pause
//! menu and victory/defeat screens (`rhviewer::game`); `--screenshot` renders one frame headless.

mod formation;

use anyhow::{Context, Result, bail};
use rhviewer::accessibility::{self, ColorPalette};
use rhviewer::actions::quick::{QuickActions, QuickCommand};
use rhviewer::actions::Order;
use rhviewer::audio::mixer::VoiceId;
use rhviewer::audio::triggers::{GameplayAudio, play_script_ui_event, resolve_dialog_wav};
use rhviewer::audio::{Audio, SoundScene, jingle, MissionMusic, resolve_mission_music};
use rhviewer::campaign::Campaign;
use rhviewer::formats::bank::SpriteBank;
use rhviewer::game::{self, Command, GameFlow, OutcomeChoice, OutcomePage, State};
use rhviewer::gamedata::GameData;
use rhviewer::gamedata::GameData as Gd;
use rhviewer::highlight::Pointed;
use rhviewer::input::gamepad::{Gamepads, PadCommand, PadContext, PadOutput};
use rhviewer::input::{BindAction, InputBindings, KeyBindingSet};
use rhviewer::orders::ClickTracker;
use rhviewer::render::profile::{self, Stage};
use rhviewer::render::{stroke, Camera, DrawOptions, SceneRenderer};
use rhviewer::save::{
    ProfileStore, SaveHeader, SaveSlot, SessionState, load_campaign_progress, load_from_slot,
    load_settings, now_unix_secs, profiles_root, save_campaign_progress, save_settings,
    campaign::MissionCampaign, mission::{encode_snapshot, save_snapshot}, set_active_profile, slot_path,
};
use rhviewer::scene::{Scene, TICK_SECONDS};
use rhviewer::script::ScriptRuntime;
use rhviewer::script::host::{Outcome, UiEvent};
use rhviewer::text::{Popup, TextSystem, mission_to_red_code};
use rhviewer::ui::assets::menu_text;
use rhviewer::ui::campaign_map::{self, MapHit, TeamHit};
use rhviewer::ui::cheats;
use rhviewer::ui::dialogue as dialogue_menu;
use rhviewer::ui::leave_prompt;
use rhviewer::ui::loading::{self, LoadingScreen};
use rhviewer::ui::assets::ui_point;
use rhviewer::ui::paint::save_canvas_png;
use rhviewer::ui::{Hud, Menu, MenuScreen, MenuSettings, SaveLoadMode, Ui, UiAction, UiTextures};

use sdl3::event::Event;
use sdl3::keyboard::{Keycode, Mod, Scancode};
use sdl3::mouse::MouseButton;
use sdl3::pixels::PixelFormat;
use sdl3::render::{Canvas, FRect, RenderTarget, TextureCreator};
use sdl3::surface::Surface;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Instant;

const USAGE: &str = "\
usage: rhviewer [MISSION] [options]
       rhviewer --list [--data DIR]

  MISSION / --mission M   start mission M directly (e.g. H01_Lin_VL; Data/Levels/<M>.rhm), skipping
                          the main menu (the briefing is still shown); without it the main menu opens
  --data DIR              game directory containing DATA/ (default ../game)
  --zoom Z                initial zoom factor (default 0.6, range 0.3..2)
  --debug                 start with the debug keys enabled (F12 toggles them)
  --overlay               start with the debug overlay on (debug key F1)
  --colorblind            start with the colour-blind-safe gameplay palette (also in Options -> Accessibility)
  --skip-briefing         start --mission without its briefing
  --no-cinematics         do not play the intro / outro movies
  --seed N                campaign random seed (default: time)
  --hd-characters         use local HD characters in a mission screenshot
  --screenshot OUT.png    render one frame offscreen to OUT.png and exit (no window)
  --ui SCREEN             with --screenshot: draw a game screen: menu, select, options, saveload, loading,
                          map, team, team-big, camp (no mission needed), briefing, hud, hud-bow, pause, victory, defeat,
                          stats, stats-defeat (need MISSION); hud-bow = bow armed over the nearest character
                          out of bow range (walk-to-range cursor and preview)
  --mouse X,Y             with --ui: mouse position (cursor and hover)
  --at X,Y                map point to centre on (default: first hero start)
  --size WxH              view / screenshot size (default 1280x720)
  --full                  screenshot the whole map (ignores --at/--size)
  --time SECONDS          simulated time for the screenshot (default 0)
  --no-script             do not run the mission script (.scb)
  --order X,Y             headless test: order hero --hero N (default 0) to map point X,Y at time 0;
                          the screenshot shows it --time seconds later with its path
  --run                   with --order: run instead of walk
  --hero N                with --order: which hero (index among the heroes, default 0)
  --graph                 draw the pathfinder corner graph (debug key Shift+G)
  --profile               print per-second frame timings and a summary on exit (also RH_PROFILE=1;
                          RH_PROFILE=sync adds a GPU sync point per frame to estimate GPU time)
  --bench MISSION         benchmark: play MISSION with vsync off and a fixed 60 Hz step while the
                          camera sweeps the map (pan + zoom), then print the profile and exit
  --bench-seconds N       length of the --bench sweep in simulated seconds (default 20)
  --bench-shot OUT.png    with --bench: save 8 frames spread over the sweep (GPU read-back) as
                          OUT-1.png .. OUT-8.png (the last is the final frame)
  --bench-overlays        with --bench: all heroes selected, enemy view cones and the accessible-areas
                          overlay on
  --render-driver NAME    SDL render driver (vulkan, opengl, opengles2, gpu, software; also
                          SDL_RENDER_DRIVER=NAME)
  --vsync on|off          present with or without vsync (default on; off with --bench)

Game keys (WASD): left click selects heroes (Shift adds), double left click empty ground deselects.
Left-drag to box-select; right-drag empty ground with a group to form a line. V + right click appends an order.
Ctrl + right click a knocked-out soldier to finish him off (Will Scarlet). Heal: click a portrait. Shield: press the same action again to lower it. Esc / X deselects (Esc again pauses).
Right click ground moves selected heroes (double right-click runs); right click a character/body,
scroll, target or door for its context action; right-drag on a hostile enemy performs a directional sword gesture
(thrust, slash, or circular sweep). G/H/J arm action 1..3, then left click a character or target. 1-5 select,
Q all, X none, C crouch, E stand, WASD scroll (Shift faster, works while paused), right/middle drag pans, wheel or +/- zoom,
0 resets zoom (0.6; again: 1:1), Space or Pause pauses/unpauses (orders can still be given),
[ / ] slow down / speed up the game (0.5x, 1x, 2x, 3x), Tab toggles accessible-areas overlay, Enter/Space/Esc or left click closes a story popup, Esc otherwise opens pause,
Z plans a QuickAction (orders go into a hero slot; Z again = next of 3 slots), Shift+Space or the Horn launches
everyone's first, portrait slot buttons launch / right click clears, Backspace clears everyone's, Shift+left-click near a
door moves selected heroes through the house, F5 quicksave, F9 quickload. HUD: portraits select,
minimap moves the camera, buttons crouch / stand /
select all / objectives / minimap / accessible overlay / zoom / horn / menu.
Debug keys (F12 toggles): F1 overlay, Shift+G pathfinder graph, L labels, O occlusion outlines,
M wall masks, N night/fog tint, F7 win, F8 lose.";

/// Widest zoom-out **[eng]**: far zoom is the default so the player can play from higher up;
/// `MenuSettings::wide_zoom = false` restores the classic range ([`CLASSIC_MIN_ZOOM`]). R44
/// playtest ("I'd like to zoom out a little more"): 0.4 → 0.3.
const MIN_ZOOM: f32 = 0.3;
/// At the wide zoom-out floor the whole level fills only this share of the window on its tighter
/// axis, leaving a border around it ([`zoom_range`]) **[eng]**: R42–R43 stopped exactly where the
/// level fitted (about 0.86 on the smaller levels at 1080p), which playtesting found too close.
const LEVEL_FIT_SHARE: f32 = 0.8;
const CLASSIC_MIN_ZOOM: f32 = 0.75;
/// The remade art has two pixels to each of the map's: closer than this it is only blurred **[eng]**.
const MAX_ZOOM: f32 = 2.0;
/// Missions start zoomed out **[eng]** (still clamped to [`zoom_range`]).
const DEFAULT_ZOOM: f32 = 0.6;
const ZOOM_STEP: f32 = 1.12;
/// Autosave: a few seconds into a mission, then every 3 minutes of game time **[eng]**.
const AUTOSAVE_FIRST_SECS: f64 = 5.0;
const AUTOSAVE_EVERY_SECS: f64 = 180.0;
/// Rewind (F6): a snapshot in memory every 10 s of game time, the last 12 kept (2 minutes) **[eng]**.
const REWIND_EVERY_SECS: f64 = 10.0;
const REWIND_KEEP: usize = 12;
/// F6 goes back to a snapshot at least this much older than now, so a press just after one still goes back.
const REWIND_MIN_SECS: f64 = 3.0;

/// Game speeds `[` / `]` step through **[eng]** (Game.exe runs at 1x only).
const SPEEDS: [f64; 4] = [0.5, 1.0, 2.0, 3.0];
/// Height of the HUD's bottom tray in logical UI pixels (`Hud::hits_ui`).
const HUD_TRAY_H: f32 = 80.0;
/// Smooth zoom: the zoom closes this fraction of the gap to its goal per second, exponentially
/// (`1 - e^(-rate * dt)`), so a wheel notch settles in about 150 ms.
const ZOOM_RATE: f32 = 18.0;

#[derive(Default)]
struct Args {
    mission: Option<String>,
    data: PathBuf,
    zoom: f32,
    overlay: bool,
    colorblind: bool,
    debug: bool,
    skip_briefing: bool,
    no_cinematics: bool,
    seed: Option<u32>,
    screenshot: Option<PathBuf>,
    hd_characters: bool,
    ui: Option<String>,
    mouse: Option<(f32, f32)>,
    at: Option<(f32, f32)>,
    size: (u32, u32),
    full: bool,
    time: f64,
    list: bool,
    no_script: bool,
    order: Option<(f32, f32)>,
    run: bool,
    hero: usize,
    graph: bool,
    profile: bool,
    bench: bool,
    bench_seconds: f64,
    bench_shot: Option<PathBuf>,
    bench_overlays: bool,
    render_driver: Option<String>,
    vsync: Option<bool>,
}

fn parse_pair<T: std::str::FromStr>(s: &str, sep: char) -> Result<(T, T)> {
    let (a, b) = s.split_once(sep).with_context(|| format!("expected A{sep}B, got {s:?}"))?;
    match (a.trim().parse(), b.trim().parse()) {
        (Ok(a), Ok(b)) => Ok((a, b)),
        _ => bail!("cannot parse {s:?}"),
    }
}

fn parse_args() -> Result<Args> {
    let mut a = Args {
        data: "../game".into(),
        zoom: DEFAULT_ZOOM,
        size: (1280, 720),
        bench_seconds: 20.0,
        ..Default::default()
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut val = || it.next().with_context(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            "--data" => a.data = val()?.into(),
            "--mission" => a.mission = Some(val()?),
            "--zoom" => a.zoom = val()?.parse().context("--zoom")?,
            "--overlay" => a.overlay = true,
            "--colorblind" => a.colorblind = true,
            "--debug" => a.debug = true,
            "--skip-briefing" => a.skip_briefing = true,
            "--no-cinematics" => a.no_cinematics = true,
            "--seed" => a.seed = Some(val()?.parse().context("--seed")?),
            "--hd-characters" => a.hd_characters = true,
            "--screenshot" => a.screenshot = Some(val()?.into()),
            "--ui" => a.ui = Some(val()?),
            "--mouse" => a.mouse = Some(parse_pair(&val()?, ',')?),
            "--at" => a.at = Some(parse_pair(&val()?, ',')?),
            "--size" => a.size = parse_pair(&val()?, 'x')?,
            "--full" => a.full = true,
            "--time" => a.time = val()?.parse().context("--time")?,
            "--list" => a.list = true,
            "--no-script" => a.no_script = true,
            "--order" => a.order = Some(parse_pair(&val()?, ',')?),
            "--run" => a.run = true,
            "--hero" => a.hero = val()?.parse().context("--hero")?,
            "--graph" => a.graph = true,
            "--profile" => a.profile = true,
            "--bench" => {
                a.mission = Some(val()?);
                (a.bench, a.skip_briefing, a.no_cinematics) = (true, true, true);
            }
            "--bench-seconds" => a.bench_seconds = val()?.parse().context("--bench-seconds")?,
            "--bench-shot" => a.bench_shot = Some(val()?.into()),
            "--bench-overlays" => a.bench_overlays = true,
            "--render-driver" => a.render_driver = Some(val()?),
            "--vsync" => a.vsync = Some(matches!(val()?.as_str(), "on" | "1" | "true")),
            s if s.starts_with('-') => bail!("unknown option {s}\n\n{USAGE}"),
            s if a.mission.is_none() => a.mission = Some(s.to_string()),
            s => bail!("unexpected argument {s}"),
        }
    }
    if a.zoom.is_nan() || a.zoom <= 0.0 || a.size.0 == 0 || a.size.1 == 0 {
        bail!("invalid --zoom or --size");
    }
    a.zoom = a.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    Ok(a)
}

fn main() -> Result<()> {
    let args = parse_args()?;
    let gd = GameData::new(&args.data)?;
    if args.list {
        let mut names: Vec<String> = std::fs::read_dir(gd.require(&["DATA", "Levels"])?)?
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.strip_suffix(".rhm").map(str::to_string))
            .collect();
        names.sort();
        println!("{}", names.join("\n"));
        return Ok(());
    }
    let bank = SpriteBank::open_game_shared(&gd)?;
    match (&args.screenshot, &args.ui) {
        (Some(out), None) => {
            let Some(mission) = args.mission.as_deref() else { bail!("{USAGE}") };
            let mut scene = load_scene(&gd, mission, None)?;
            let script = load_script(&args, &gd, &scene, None)?;
            screenshot(&args, &gd, &mut scene, script, &bank, out)
        }
        (Some(out), Some(ui)) => ui_screenshot(&args, &gd, &bank, ui, out),
        (None, _) => run_game(&args, &gd, &bank),
    }
}

fn load_scene(gd: &Gd, mission: &str, team: Option<&[String]>) -> Result<Scene> {
    let scene = Scene::load_with_team(gd, mission, team)?;
    for w in &scene.warnings {
        eprintln!("warning: {w}");
    }
    eprintln!(
        "{}: level {} mode {:#x}, backdrop {} ({}x{}), {} sprites, {} hero starts",
        scene.mission_name,
        scene.mission.level,
        scene.mission.mode,
        scene.backdrop_path.display(),
        scene.backdrop.width,
        scene.backdrop.height,
        scene.sprites.len(),
        scene.mission.heroes.len()
    );
    Ok(scene)
}

fn load_script(args: &Args, gd: &Gd, scene: &Scene, flow: Option<&GameFlow>) -> Result<Option<ScriptRuntime>> {
    let mut script = if args.no_script { None } else { ScriptRuntime::load(gd, scene)? };
    if let Some(rt) = script.as_mut() {
        if let Some(f) = flow {
            f.link_script(rt);
        }
        rt.start(scene);
    }
    Ok(script)
}

fn load_campaign(gd: &Gd, seed: Option<u32>) -> Option<Campaign> {
    let seed = seed.unwrap_or_else(|| {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_secs() as u32)
    });
    let mut c = warn("campaign", Campaign::load(gd, seed))?;
    if let Some(prog) = load_campaign_progress() {
        prog.apply_to(&mut c);
    }
    Some(c)
}

fn shift_held(m: Mod) -> bool {
    m.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD)
}

fn ctrl_held(m: Mod) -> bool {
    m.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD)
}

#[derive(Default, Clone, Copy)]
struct Debug {
    keys: bool,
    opts: DrawOptions,
    graph: bool,
    frozen: bool,
}

struct Session<'tc, C> {
    scene: Scene,
    /// Deployed hero `.rhs` stems passed to `Scene::load_with_team` (empty = default SCOT heroes).
    team: Vec<String>,
    script: Option<ScriptRuntime>,
    renderer: SceneRenderer<'tc, C>,
    hud: Hud,
    cam: Camera,
    sel: Selection,
    /// Order armed by G/H/J (keyset1 Action 1..3), carried out on the next left or right click on a character.
    armed: Option<Order>,
    quick_actions: QuickActions,
    go_behind_house_held: bool,
    clicks: ClickTracker,
    /// Simulated time (seconds) and the last scene tick stepped.
    time: f64,
    sim_tick: u64,
    script_focus: Option<(f32, f32)>,
    /// Queued `ShowDialogBox` (#17) popup entries waiting to be dismissed.
    dialog_popups: VecDeque<Popup>,
    /// Matching spoken dialogue WAV paths (`2047/data/Text/Dialogues/`) for `dialog_popups`.
    dialog_wavs: VecDeque<Option<String>>,
    dialog_voice: Option<VoiceId>,
    dialog_line_started: bool,
    stop_dialog_voice: bool,
    /// Dialogue each `dialog_popups` line belongs to (one `RHMenuDialogue` per `ShowDialogBox`).
    dialog_groups: VecDeque<u64>,
    dialog_group_serial: u64,
    /// Voice spoken for the front dialogue-menu line; its end advances the line (`FUN_0052b530`).
    dialog_menu_voice: Option<VoiceId>,
    /// Mouth of the speaker's portrait and when it last moved.
    dialog_mouth: (dialogue_menu::Mouth, std::time::Instant),
    /// Last drawn dialogue popup box and the pointer, for the Skip / End buttons (`ui::dialogue`).
    dialog_box: Option<rhviewer::ui::assets::RectI>,
    dialog_mouse: (f32, f32),
    /// Button held down: 0 = skip line / yes, 1 = end / no.
    dialog_press: Option<usize>,
    gameplay_audio: GameplayAudio,
    /// Script UI events (`Speech`, `Dialog`) waiting to be dispatched to `Audio`.
    pending_ui_events: Vec<UiEvent>,
    /// The left button went down on the HUD (its release must not reach the map).
    ui_press: bool,
    fov_held: bool,
    shift_held: bool,
    ctrl_held: bool,
    alpha_fov: bool,
    color_palette: ColorPalette,
    voice_captions: bool,
    fov_toggle: bool,
    reduced_flashes: bool,
    /// Gameplay paused via `Space` (camera scroll/zoom still works while simulation pauses).
    paused: bool,
    /// Game speed, one of [`SPEEDS`] **[eng]**; not saved, every mission starts at 1x.
    speed: f64,
    /// In-memory snapshots for F6, oldest first: (game time, save bytes) **[eng]**.
    rewind: std::collections::VecDeque<(f64, Vec<u8>)>,
    /// Game time of the next rewind snapshot / autosave (`None` until the first frame of play).
    next_rewind: Option<f64>,
    next_autosave: Option<f64>,
    music: MissionMusic,
    /// Campaign purse at mission start when `in_campaign`, or `None` for standalone missions.
    campaign_money: Option<i32>,
    known_lucky: std::collections::BTreeSet<usize>,
    pending_lucky_notices: VecDeque<usize>,
    /// `(hero_sprite, pos)` queued for PC bark `E19` (`0x13`, `FUN_004a05a0` `0x4a05c8`).
    pending_clover_barks: Vec<(usize, (f32, f32))>,
    /// To play this frame (`jingle`).
    jingles: Vec<u8>,
    /// The band's money at the last look, for its jingle.
    jingle_money: Option<i32>,
    /// Smooth zoom in progress **[eng]**: the zoom eases toward this goal ([`Session::step_zoom`]).
    zoom_goal: Option<ZoomGoal>,
    /// Zoom of the running cutscene (`SetZoom`) and the player's own, which he gets back **[eng]**.
    scene_zoom: Option<(f32, f32)>,
    wide_zoom: bool,
    /// HUD / popup magnification this frame (`MenuSettings::ui_scale` for the window size).
    ui_scale: f32,
    /// Stance items and selection seen last frame ([`Session::sync_item_stances`]); `None` until
    /// the first frame, so a loaded save fires nothing.
    stance_watch: Option<(BTreeMap<usize, Order>, Vec<usize>)>,
}

/// Target of a smooth zoom: the zoom to reach and the screen point kept fixed (`None` = centre).
#[derive(Debug, Clone, Copy)]
struct ZoomGoal {
    zoom: f32,
    anchor: Option<(f32, f32)>,
}

impl<'tc, C> Session<'tc, C> {
    #[allow(clippy::too_many_arguments)]
    fn load(
        args: &Args,
        gd: &Gd,
        bank: &'tc SpriteBank,
        creator: &'tc TextureCreator<C>,
        sys: &mut TextSystem,
        mission: &str,
        view: (u32, u32),
        settings: &MenuSettings,
        flow: Option<&GameFlow>,
    ) -> Result<Self> {
        Self::load_with_progress(args, gd, bank, creator, sys, mission, view, settings, flow, |_, _, _| {})
    }

    #[allow(clippy::too_many_arguments)]
    fn load_with_progress(
        args: &Args,
        gd: &Gd,
        bank: &'tc SpriteBank,
        creator: &'tc TextureCreator<C>,
        sys: &mut TextSystem,
        mission: &str,
        view: (u32, u32),
        settings: &MenuSettings,
        flow: Option<&GameFlow>,
        mut on_step: impl FnMut(&TextSystem, f32, usize),
    ) -> Result<Self> {
        on_step(sys, 0.15, loading::STEP_MAP);
        let team = flow.and_then(|f| f.team_for_load(mission));
        let mut scene = load_scene(gd, mission, team.as_deref())?;
        scene.actions.auto_continue_melee = settings.auto_continue_melee;
        // `PAM` is a process global (`DAT_006c07de`): it outlives the mission (review R33 L3).
        scene.ai.stupid_melee = rhviewer::ui::cheats::pam();
        let diff = flow
            .filter(|f| f.in_campaign)
            .and_then(|f| f.campaign.as_ref())
            .map_or_else(|| difficulty_to_level(settings.difficulty), |c| c.difficulty);
        scene.set_difficulty(diff);
        if let Some(f) = flow {
            f.apply_campaign_to_scene(&mut scene);
            f.name_heroes(&mut scene);
        }
        on_step(sys, 0.50, loading::STEP_SCRIPTS);
        let script = load_script(args, gd, &scene, flow)?;
        // Push the scripts' `Initialize` state (TOTO PCs deactivated until rescued) into the scene
        // before anything reads `heroes()`: the HUD, the first selection, the audio (review R36 H2).
        if let Some(rt) = script.as_ref() {
            rt.apply(&mut scene);
        }
        let campaign = flow.and_then(|f| f.campaign.as_ref());
        let session = Self::finish_load(
            args, gd, bank, creator, sys, view, settings, scene, script, team.unwrap_or_default(),
            campaign, flow.is_some_and(|f| f.in_campaign), None, &mut on_step,
        )?;
        on_step(sys, 1.0, loading::STEP_BONUSES);
        Ok(session)
    }

    #[allow(clippy::too_many_arguments)]
    fn load_saved_with_progress(
        args: &Args,
        gd: &Gd,
        bank: &'tc SpriteBank,
        creator: &'tc TextureCreator<C>,
        sys: &mut TextSystem,
        decoded: &rhviewer::save::DecodedSave,
        view: (u32, u32),
        settings: &MenuSettings,
        campaign: Option<&Campaign>,
        mut on_step: impl FnMut(&TextSystem, f32, usize),
    ) -> Result<(Self, SessionState)> {
        on_step(sys, 0.15, loading::STEP_MAP);
        let mut scene = load_scene(gd, &decoded.header.mission_name, decoded.team_for_load())?;
        on_step(sys, 0.50, loading::STEP_SCRIPTS);
        let mut script = if args.no_script { None } else { ScriptRuntime::load(gd, &scene)? };
        rhviewer::reinforce::restore(&decoded.reinforce, &mut scene, script.as_mut(), gd)?;
        let st = decoded.restore(&mut scene, script.as_mut())?;
        // The AI serializer restores the `PAM` global with the save (`0x4148b0`).
        rhviewer::ui::cheats::set_pam(scene.ai.stupid_melee);
        scene.actions.auto_continue_melee = settings.auto_continue_melee;
        let session = Self::finish_load(
            args, gd, bank, creator, sys, view, settings, scene, script, decoded.team.clone(),
            campaign, decoded.header.in_campaign, Some(&st), &mut on_step,
        )?;
        Ok((session, st))
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_load(
        args: &Args,
        gd: &Gd,
        bank: &'tc SpriteBank,
        creator: &'tc TextureCreator<C>,
        sys: &mut TextSystem,
        view: (u32, u32),
        settings: &MenuSettings,
        mut scene: Scene,
        script: Option<ScriptRuntime>,
        team: Vec<String>,
        campaign: Option<&Campaign>,
        in_campaign: bool,
        saved: Option<&SessionState>,
        on_step: &mut impl FnMut(&TextSystem, f32, usize),
    ) -> Result<Self> {
        sys.set_mission(&scene.mission_name);
        on_step(sys, if saved.is_some() { 0.75 } else { 0.72 }, loading::STEP_ELEMENTS);
        let mut renderer = SceneRenderer::new(creator, bank, &scene)?;
        renderer.set_mark_art(&sys.default_res)?;
        renderer.outlines = settings.display_outlines;
        renderer.occluded_outlines = settings.display_outlines;
        renderer.transparent_shadows = settings.transparent_shadows;
        renderer.stronger_shadows = settings.stronger_shadows;
        renderer.set_hd_characters(settings.hd_characters, None);
        renderer.set_remade_art(settings.remade_art, &scene);
        renderer.color_palette = settings.color_palette;
        renderer.reduced_flashes = settings.reduced_flashes;
        if settings.hd_backgrounds {
            eprintln!("{}", renderer.set_hd_backgrounds(true, None));
        }
        scene.background_animations = settings.background_animations;
        scene.effect_animations = settings.effect_animations;
        let mut hud = Hud::new(gd, sys, &scene)?;
        hud.set_view_size(view.0, view.1);
        hud.color_palette = settings.color_palette;
        hud.reduced_flashes = settings.reduced_flashes;
        let map = (scene.backdrop.width, scene.backdrop.height);
        let (lo, hi) = zoom_range(map, view, settings.wide_zoom);
        let (cam, heroes) = if let Some(st) = saved {
            hud.shield_aim = st.shield_aim;
            hud.show_minimap = st.show_minimap;
            hud.show_objectives = st.show_objectives;
            hud.show_enemy_fov = st.show_enemy_fov;
            hud.restore_reveal(st.minimap_reveal.clone());
            let mut cam = Camera { x: st.cam_x, y: st.cam_y, zoom: st.cam_zoom.clamp(lo, hi) };
            cam.clamp(map, view);
            (cam, st.selected_heroes.clone())
        } else {
            let focus = args.at.unwrap_or_else(|| {
                let f = scene.default_focus();
                (f.0 as f32, f.1 as f32)
            });
            let mut cam = game::camera_on(&scene, view, args.zoom.clamp(lo, hi), focus);
            cam.keep_inside(map, view, HUD_TRAY_H * settings.ui_scale.factor(view));
            (cam, scene.start_hero().into_iter().collect())
        };
        let sel = Selection { heroes, ..Default::default() };
        on_step(sys, if saved.is_some() { 0.92 } else { 0.88 }, loading::STEP_SOUND);
        let mut gameplay_audio = GameplayAudio::new(gd, &scene);
        gameplay_audio.sync_forbidden_remarks(script.as_ref());
        let music_tracks = resolve_mission_music(
            campaign,
            &scene.mission_name,
            &scene.mission.level,
            scene.mission.mode,
        );
        let active = campaign.filter(|_| in_campaign);
        let campaign_money = active.map(|c| c.money);
        if saved.is_none() && let Some(c) = active {
            scene.world.bonuses.clovers = c.clovers;
        }
        let known_lucky = scene.world.bonuses.lucky.clone();
        let mut s = Session {
            scene,
            team,
            script,
            renderer,
            hud,
            cam,
            sel,
            armed: saved.and_then(|st| st.armed),
            quick_actions: saved.map(|st| st.quick_actions.clone()).unwrap_or_default(),
            go_behind_house_held: false,
            clicks: ClickTracker::default(),
            time: saved.map_or(0.0, |st| f64::from_bits(st.time_bits)),
            sim_tick: saved.map_or(0, |st| st.sim_tick),
            script_focus: saved.and_then(|st| st.script_focus),
            dialog_popups: VecDeque::new(),
            dialog_wavs: VecDeque::new(),
            dialog_voice: None,
            dialog_line_started: false,
            stop_dialog_voice: false,
            dialog_groups: VecDeque::new(),
            dialog_group_serial: 0,
            dialog_menu_voice: None,
            dialog_mouth: (dialogue_menu::Mouth::default(), std::time::Instant::now()),
            dialog_box: None,
            dialog_mouse: (0.0, 0.0),
            dialog_press: None,
            gameplay_audio,
            pending_ui_events: Vec::new(),
            ui_press: false,
            fov_held: false,
            shift_held: false,
            ctrl_held: false,
            alpha_fov: settings.alpha_fov,
            color_palette: settings.color_palette,
            voice_captions: settings.voice_captions,
            fov_toggle: settings.fov_toggle,
            reduced_flashes: settings.reduced_flashes,
            paused: false,
            speed: 1.0,
            rewind: std::collections::VecDeque::new(),
            next_rewind: None,
            next_autosave: None,
            music: match saved {
                Some(st) => MissionMusic::from_restored(music_tracks, st.music_track.as_deref(), st.music_weights, st.sim_tick),
                None => MissionMusic::new(music_tracks),
            },
            campaign_money,
            known_lucky,
            pending_lucky_notices: VecDeque::new(),
            pending_clover_barks: Vec::new(),
            jingles: Vec::new(),
            jingle_money: None,
            zoom_goal: None,
            scene_zoom: None,
            wide_zoom: settings.wide_zoom,
            ui_scale: settings.ui_scale.factor(view),
            stance_watch: None,
        };
        s.sync_scene_campaign_money();
        s.sync_hud(sys);
        Ok(s)
    }

    fn save_to_slot(
        &self,
        slot: SaveSlot,
        sys: &TextSystem,
        flow: &GameFlow,
        difficulty: rhviewer::ui::Difficulty,
        music: Option<(&str, f64)>,
    ) -> Result<()> {
        let (header, st, snapshot) = self.save_parts(sys, flow, difficulty, music)?;
        let path = slot_path(slot).context("cannot determine save directory")?;
        save_snapshot(&path, &header, &st, &self.scene, self.script.as_ref(), &self.team, snapshot.as_ref())
    }

    /// The save as bytes, for the rewind **[eng]**.
    fn snapshot_bytes(
        &self,
        sys: &TextSystem,
        flow: &GameFlow,
        difficulty: rhviewer::ui::Difficulty,
        music: Option<(&str, f64)>,
    ) -> Result<Vec<u8>> {
        let (header, st, snapshot) = self.save_parts(sys, flow, difficulty, music)?;
        encode_snapshot(&header, &st, &self.scene, self.script.as_ref(), &self.team, snapshot.as_ref())
    }

    /// What a save holds besides the scene and script: header, session state, campaign snapshot.
    fn save_parts(
        &self,
        sys: &TextSystem,
        flow: &GameFlow,
        difficulty: rhviewer::ui::Difficulty,
        music: Option<(&str, f64)>,
    ) -> Result<(SaveHeader, SessionState, Option<MissionCampaign>)> {
        let mission_title = game::briefing_text(sys, &self.scene.mission_name)
            .map(|(t, _, _)| t)
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| self.scene.mission_name.clone());
        let header = SaveHeader {
            version: rhviewer::save::SAVE_VERSION,
            mission_name: self.scene.mission_name.clone(),
            mission_title,
            timestamp_secs: now_unix_secs(),
            sim_tick: self.sim_tick,
            in_campaign: flow.in_campaign,
            difficulty,
        };
        let st = SessionState {
            time_bits: self.time.to_bits(),
            sim_tick: self.sim_tick,
            cam_x: self.cam.x,
            cam_y: self.cam.y,
            cam_zoom: self.cam.zoom,
            selected_heroes: self.sel.heroes.clone(),
            armed: self.armed,
            shield_aim: self.hud.shield_aim,
            script_focus: self.script_focus,
            show_minimap: self.hud.show_minimap,
            show_objectives: self.hud.show_objectives,
            show_enemy_fov: self.hud.show_enemy_fov,
            minimap_reveal: self.hud.reveal.clone(),
            music_track: music.map(|(t, _)| t.to_string()),
            music_pos_secs: music.map_or(0.0, |(_, p)| p),
            music_weights: self.music.weights(),
            quick_actions: self.quick_actions.clone(),
        };
        let snapshot = flow.campaign_snapshot();
        if header.in_campaign && snapshot.as_ref().is_none_or(|mc| !mc.mission.eq_ignore_ascii_case(&header.mission_name)) {
            bail!("missing or mismatched campaign snapshot");
        }
        Ok((header, st, snapshot))
    }

    /// Whether the mission is in plain play: no popup, dialogue or end prompt, no outcome decided.
    fn steady(&self) -> bool {
        !self.paused && !self.popup_open() && self.script.as_ref().is_none_or(|rt| rt.host.outcome.is_none())
    }

    /// Keep a rewind snapshot when one is due; true when an autosave is due **[eng]**.
    fn keep_history(&mut self, sys: &TextSystem, flow: &GameFlow, music: Option<(&str, f64)>) -> bool {
        if !self.steady() {
            return false;
        }
        let now = self.time;
        if now >= *self.next_rewind.get_or_insert(now) {
            let diff = level_to_difficulty(self.scene.difficulty());
            match self.snapshot_bytes(sys, flow, diff, music) {
                Ok(bytes) => {
                    self.rewind.push_back((now, bytes));
                    while self.rewind.len() > REWIND_KEEP {
                        self.rewind.pop_front();
                    }
                }
                Err(e) => eprintln!("warning: rewind snapshot: {e:#}"),
            }
            self.next_rewind = Some(now + REWIND_EVERY_SECS);
        }
        let due = *self.next_autosave.get_or_insert(now + AUTOSAVE_FIRST_SECS);
        if now >= due {
            self.next_autosave = Some(now + AUTOSAVE_EVERY_SECS);
            return true;
        }
        false
    }

    /// The newest snapshot at least [`REWIND_MIN_SECS`] old, dropping it and the newer ones.
    fn take_rewind(&mut self) -> Option<(f64, Vec<u8>)> {
        let i = self.rewind.iter().rposition(|(t, _)| self.time - t >= REWIND_MIN_SECS)?;
        self.rewind.truncate(i + 1);
        self.rewind.pop_back()
    }

    fn tick(&self) -> u64 {
        (self.time / TICK_SECONDS) as u64
    }

    fn to_map(&self, sx: f32, sy: f32) -> (f32, f32) {
        (self.cam.x + sx / self.cam.zoom, self.cam.y + sy / self.cam.zoom)
    }

    fn advance_scene(&mut self, tick: u64) {
        while self.sim_tick < tick {
            self.sim_tick += 1;
            rhviewer::script::runtime::step_scene(&mut self.scene, self.script.as_mut(), self.sim_tick);
            self.observe_clover_saves();
            self.observe_beggars();
            let action_events = self.scene.drain_action_events();
            self.gameplay_audio.observe_tick(&self.scene, self.sim_tick, &action_events);
        }
    }

    fn advance(&mut self, dt: f64, view: (u32, u32)) {
        if self.paused || (self.popup_open() && self.script.as_ref().is_none_or(|rt| rt.popup_auto_close.is_none())) {
            return;
        }
        self.time += dt * self.speed;
        let tick = self.tick();
        // A script scroll starts from the view on screen.
        if let Some(rt) = self.script.as_mut().filter(|rt| rt.tick <= tick)
            && rt.camera_idle()
        {
            let centre = self.cam.center(view);
            rt.host.camera.pos = Some(centre);
            self.script_focus = Some(centre);
        }
        while self.script.as_ref().is_some_and(|rt| rt.tick <= tick) {
            let script_tick = self.script.as_ref().unwrap().tick;
            self.advance_scene(script_tick);
            self.sync_script_selection();
            if let Some(rt) = self.script.as_mut() {
                rt.tick(&mut self.scene);
                if let Some(show) = rt.host.map_displayed.take() {
                    self.hud.show_minimap = show != 0;
                }
                // #107 works like the Display outlines key (HUD message 0x27).
                if let Some(on) = rt.host.outlines_request.take() {
                    (self.renderer.outlines, self.renderer.occluded_outlines) = (on, on);
                }
                for ev in rt.take_ui_events() {
                    eprintln!("script @{:.2}s: {ev:?}", rt.tick as f64 * TICK_SECONDS);
                    self.pending_ui_events.push(ev);
                }
                for e in rt.errors.drain(..) {
                    eprintln!("script error: {e}");
                }
            }
            self.gameplay_audio.sync_forbidden_remarks(self.script.as_ref());
            if self.popup_open() && self.script.as_ref().is_none_or(|rt| rt.popup_auto_close.is_none()) {
                self.time = self.script.as_ref().unwrap().tick as f64 * TICK_SECONDS;
                break;
            }
        }
        if !self.popup_open() {
            self.advance_scene(tick);
        }
        let focus = self.script.as_ref().and_then(|rt| rt.camera_focus());
        if let Some(f) = focus
            && focus != self.script_focus
        {
            self.cam = game::camera_on(&self.scene, view, self.cam.zoom, f);
            let map = (self.scene.backdrop.width, self.scene.backdrop.height);
            self.cam.keep_inside(map, view, HUD_TRAY_H * self.ui_scale);
        }
        self.script_focus = focus;
    }

    /// One step slower (`-1`) or faster (`1`) through [`SPEEDS`], stopping at either end **[eng]**.
    fn change_speed(&mut self, step: i32) {
        let i = SPEEDS.iter().position(|&v| v == self.speed).unwrap_or(1) as i32;
        self.speed = SPEEDS[(i + step).clamp(0, SPEEDS.len() as i32 - 1) as usize];
        self.hud.speed = self.speed as f32;
    }

    fn popup_open(&self) -> bool {
        // A queued dialogue box (#17 / RecordPlayDialog) is modal from the tick it is requested
        // (`FUN_0052b070` / `FUN_0052b100` run the menu inline), before `consume_script_ui` turns it into lines.
        self.script.as_ref().is_some_and(|rt| rt.popup().is_some() || !rt.host.dialog_boxes.is_empty())
            || !self.dialog_popups.is_empty()
            || self.victory_prompt_open()
    }

    fn victory_prompt_open(&self) -> bool {
        self.script.as_ref().is_some_and(|rt| rt.host.victory.prompt)
    }

    fn answer_victory_prompt(&mut self, yes: bool) {
        if let Some(rt) = self.script.as_mut() {
            rt.host.victory.answer(yes);
        }
        self.dialog_box = None;
        self.dialog_press = None;
    }

    fn dialogue_menu_open(&self) -> bool {
        !self.dialog_popups.is_empty()
    }

    /// "Skip to next line" (`FUN_0052b510` → `FUN_0052b560`): stop the voice, show the next line.
    fn dialogue_skip_line(&mut self) {
        self.dialog_popups.pop_front();
        self.dialog_wavs.pop_front();
        self.dialog_groups.pop_front();
        self.dialog_line_started = false;
        self.dialog_menu_voice = None;
        self.dialog_mouth.0 = dialogue_menu::Mouth::default();
        self.stop_dialog_voice = true;
        if self.dialog_popups.is_empty() {
            // The next dialogue's first click must not hit-test this one's rectangle.
            self.dialog_box = None;
            self.dialog_press = None;
        }
    }

    /// "End of dialogue" (`FUN_0052b520` → `FUN_00544b30`): close the whole dialogue.
    fn dialogue_end(&mut self) {
        let group = self.dialog_groups.front().copied();
        self.dialogue_skip_line();
        while group.is_some() && self.dialog_groups.front().copied() == group {
            self.dialogue_skip_line();
        }
    }

    fn observe_clover_saves(&mut self) {
        if self.scene.world.bonuses.lucky == self.known_lucky {
            return;
        }
        let newly_saved: Vec<usize> = self
            .scene
            .world
            .bonuses
            .lucky
            .difference(&self.known_lucky)
            .copied()
            .collect();
        self.known_lucky = self.scene.world.bonuses.lucky.clone();
        for h in newly_saved {
            self.pending_lucky_notices.push_back(h);
            self.queue_clover_bark(h);
            // The clover button comes up (`0x5d9e28`).
            self.jingles.push(jingle::CLOVER);
            // A clover save empties the hero's three QuickAction slots (`0x49facc..0x49fb2a`).
            self.quick_actions.forget_hero(h);
        }
    }

    /// Beggars paid this tick (`BeggarEvent::Paid`, `FUN_00471090`): the bark through the NPC bark
    /// system and the revealed scrolls on the minimap (`FUN_0054a440` / `FUN_00549f50`). Also
    /// advances the minimap reveal queue by one tick (`FUN_0054b4c0`).
    fn observe_beggars(&mut self) {
        for ev in self.scene.world.beggars.drain_events() {
            let rhviewer::world::BeggarEvent::Paid { beggar, revealed, bark, priority, .. } = ev;
            self.gameplay_audio
                .on_npc_remark(&self.scene, beggar, bark as usize, priority, self.sim_tick);
            self.hud.beggar_reply(&self.scene, &revealed, bark);
        }
        self.hud.tick_reveal();
    }

    /// Reinforcements for fallen merry men (`rhviewer::reinforce`).
    fn step_reinforcements(&mut self, flow: &mut GameFlow, gd: &Gd) {
        if flow.step_reinforcements(&mut self.scene, self.script.as_mut(), gd, self.sim_tick) {
            self.renderer.sprite_added(&self.scene);
            self.gameplay_audio.sprite_added(gd, &self.scene);
        }
    }

    fn queue_clover_bark(&mut self, hero: usize) {
        let pos = self.scene.feet_of(hero);
        self.pending_clover_barks.push((hero, pos));
    }

    fn take_lucky_notice(&mut self, sys: &TextSystem) -> Option<String> {
        let h = self.pending_lucky_notices.pop_front()?;
        let man = self.scene.actions.heroes.get(&h).and_then(|x| x.name);
        Some(game::clover_saved_message(&rhviewer::ui::pc_name(sys, &self.scene.sprites[h].label, man)))
    }

    fn sync_script_selection(&mut self) {
        let Some(rt) = self.script.as_mut() else { return };
        let mut selected_mask = 0i32;
        for &s in &self.sel.heroes {
            if let Some(e) = rt.host.world.entity_of_sprite(s)
                && let Some(k) = rt.host.world.pcs.iter().position(|&pc| pc == e)
            {
                selected_mask |= 1i32 << k.min(30);
            }
        }
        let armed_mask = self
            .armed
            .and_then(|order| self.scene.armed_hero(&self.sel.heroes, order))
            .and_then(|s| rt.host.world.entity_of_sprite(s))
            .and_then(|e| rt.host.world.pcs.iter().position(|&pc| pc == e))
            .map_or(0, |k| 1i32 << k.min(30));
        rt.host.selected_mask = selected_mask;
        rt.host.armed_mask = armed_mask;
        rt.host.outlines = self.renderer.outlines;
    }

    fn consume_script_ui(&mut self, sys: &TextSystem) {
        let Some(rt) = self.script.as_mut() else { return };
        if let Some(show) = rt.host.map_displayed.take() {
            self.hud.show_minimap = show != 0;
        }
        let boxes = std::mem::take(&mut rt.host.dialog_boxes);
        if boxes.is_empty() {
            return;
        }
        let code = mission_to_red_code(&self.scene.mission_name);
        for id in boxes {
            self.dialog_group_serial += 1;
            let group = self.dialog_group_serial;
            let mut pushed = false;
            if let (Some(code), Ok(idx)) = (code, usize::try_from(id))
                && let Some(dlg) = sys.briefing(code).and_then(|b| b.dialogs.get(idx))
            {
                for line in 0..dlg.speakers.len() {
                    if let Some((speaker, text, portrait_id)) = sys.dialog_line(code, idx, line) {
                        self.dialog_popups.push_back(Popup {
                            text_override: Some(text.to_string()),
                            speaker: Some(speaker.to_string()),
                            portrait_id: Some(portrait_id),
                            ..Popup::default()
                        });
                        self.dialog_wavs.push_back(resolve_dialog_wav(
                            sys,
                            &self.scene.mission_name,
                            idx,
                            line,
                        ));
                        self.dialog_groups.push_back(group);
                        pushed = true;
                    }
                }
            }
            if !pushed {
                self.dialog_popups.push_back(script_popup(id));
                self.dialog_wavs.push_back(None);
                self.dialog_groups.push_back(group);
            }
        }
    }

    /// Dispatch queued dialogue WAVs, script speech/dialog events, and gameplay SFX/barks to `audio`.
    /// The speaker's mouth follows the loudness of the line, once per game tick of real time **[eng]**
    /// (Game.exe: once per drawn frame, `FUN_0052b530`). Closed without a voice.
    fn move_mouth(&mut self, level: Option<f32>) {
        let (mouth, at) = &mut self.dialog_mouth;
        let Some(level) = level else {
            *mouth = dialogue_menu::Mouth::default();
            return;
        };
        if at.elapsed() >= std::time::Duration::from_millis(40) {
            *at = std::time::Instant::now();
            mouth.step(level, level.to_bits().count_ones() % 2 == 1);
        }
    }

    fn flush_audio(&mut self, audio: &mut Audio, sys: &TextSystem) {
        if self.stop_dialog_voice {
            self.stop_dialog_voice = false;
            if let Some(vid) = self.dialog_voice.take() {
                audio.stop_voice(vid);
            }
        }
        let script_popup_open = self.script.as_ref().is_some_and(|rt| rt.popup().is_some());
        // The spoken line ended: next line (`FUN_0052b530`, per-frame message `0x1000`).
        if !script_popup_open
            && let Some(vid) = self.dialog_menu_voice
            && !audio.is_voice_playing(vid)
        {
            self.dialog_voice = self.dialog_voice.filter(|&v| v != vid);
            self.dialogue_skip_line();
            self.stop_dialog_voice = false;
        }
        if !script_popup_open && !self.dialog_popups.is_empty() && !self.dialog_line_started {
            self.dialog_line_started = true;
            if let Some(Some(wav)) = self.dialog_wavs.front() {
                if let Some(old) = self.dialog_voice.take() {
                    audio.stop_voice(old);
                }
                match audio.play_dialog_wav(wav) {
                    Ok(vid) => {
                        self.dialog_voice = vid;
                        self.dialog_menu_voice = vid;
                    }
                    Err(e) => eprintln!("warning: dialog wav {wav:?}: {e:#}"),
                }
            }
        }
        self.move_mouth(self.dialog_menu_voice.and_then(|v| audio.voice_level(v)));
        for ev in std::mem::take(&mut self.pending_ui_events) {
            if let Some(vid) = play_script_ui_event(
                audio,
                sys,
                &self.scene,
                self.script.as_ref(),
                &self.gameplay_audio,
                &ev,
            ) {
                if matches!(ev, UiEvent::Dialog { .. }) {
                    if let Some(old) = self.dialog_voice.take() {
                        audio.stop_voice(old);
                    }
                    self.dialog_voice = Some(vid);
                    self.dialog_menu_voice = None;
                } else if self.voice_captions
                    && let UiEvent::Speech { speaker: Some(ent_idx), text } = ev
                    && text >= 0
                    && let Some(si) = self.script.as_ref().and_then(|rt| rt.host.world.entities.get(ent_idx)?.sprite)
                    && let Some(code) = self.gameplay_audio.actor_code(si)
                {
                    let is_hero = self.scene.actions.heroes.contains_key(&si);
                    self.hud.captions.push_bark(&self.scene, sys, si, code, text as usize, is_hero);
                }
            }
        }
        for (hero, pos) in std::mem::take(&mut self.pending_clover_barks) {
            if let Some(code) = self.gameplay_audio.actor_code(hero) {
                let _ = audio.play_bark(code, game::PC_BARK_CLOVER_LUCKY, Some(pos));
                if self.voice_captions {
                    self.hud.captions.push_bark(&self.scene, sys, hero, code, game::PC_BARK_CLOVER_LUCKY, true);
                }
            }
        }
        for n in std::mem::take(&mut self.jingles) {
            warn("jingle", audio.play_jingle(n));
        }
        self.gameplay_audio.flush(audio);
        let spoken = self.gameplay_audio.drain_spoken_barks();
        if self.voice_captions {
            for b in spoken {
                self.hud.captions.push_bark(&self.scene, sys, b.sprite, &b.actor_code, b.global_sit, b.is_hero);
            }
        }
        // Radio report bark end (`FUN_00418c40` flag 0x100 -> event 0x3b, `ai/radio.rs`), as the
        // sim tick the bark's WAV ends (deterministic, carried in the reporter's saved timer).
        self.scene.ai.bark_end_feedback = true;
        for (sprite, end) in self.gameplay_audio.drain_bark_ends() {
            self.scene.ai.radio_bark_ended(sprite, end);
        }
    }

    fn discard_audio(&mut self) {
        self.pending_ui_events.clear();
        self.pending_clover_barks.clear();
        self.jingles.clear();
        self.gameplay_audio.discard_pending();
        self.scene.ai.bark_end_feedback = false;
    }

    fn outcome(&self) -> Option<Outcome> {
        let rt = self.script.as_ref();
        rt.and_then(|rt| rt.outcome()).or_else(|| game::party_down(&self.scene, rt).then_some(Outcome::Defeat))
    }

    fn apply_graphics_settings(&mut self, s: &MenuSettings) {
        self.renderer.outlines = s.display_outlines;
        self.renderer.occluded_outlines = s.display_outlines;
        self.renderer.transparent_shadows = s.transparent_shadows;
        self.renderer.stronger_shadows = s.stronger_shadows;
        self.renderer.set_hd_characters(s.hd_characters, None);
        self.renderer.set_remade_art(s.remade_art, &self.scene);
        if s.hd_backgrounds != self.renderer.hd_requested() {
            eprintln!("{}", self.renderer.set_hd_backgrounds(s.hd_backgrounds, None));
        }
        self.scene.background_animations = s.background_animations;
        self.scene.effect_animations = s.effect_animations;
        self.alpha_fov = s.alpha_fov;
        self.color_palette = s.color_palette;
        self.voice_captions = s.voice_captions;
        self.fov_toggle = s.fov_toggle;
        self.reduced_flashes = s.reduced_flashes;
        self.renderer.color_palette = s.color_palette;
        self.renderer.reduced_flashes = s.reduced_flashes;
        self.hud.color_palette = s.color_palette;
        self.hud.reduced_flashes = s.reduced_flashes;
        if !s.voice_captions {
            self.hud.captions.clear();
        }
        self.scene.actions.auto_continue_melee = s.auto_continue_melee;
        self.wide_zoom = s.wide_zoom;
    }

    fn zoom_range(&self, view: (u32, u32)) -> (f32, f32) {
        zoom_range((self.scene.backdrop.width, self.scene.backdrop.height), view, self.wide_zoom)
    }

    /// Start a smooth zoom by `factor` from the current goal, keeping screen point `anchor` (the
    /// cursor for the wheel; `None` = view centre) over the same map point **[eng]**.
    fn zoom_by(&mut self, view: (u32, u32), anchor: Option<(f32, f32)>, factor: f32) {
        let base = self.zoom_goal.map_or(self.cam.zoom, |g| g.zoom);
        self.zoom_to(view, anchor, base * factor);
    }

    fn zoom_to(&mut self, view: (u32, u32), anchor: Option<(f32, f32)>, zoom: f32) {
        let (lo, hi) = self.zoom_range(view);
        self.zoom_goal = Some(ZoomGoal { zoom: zoom.clamp(lo, hi), anchor });
    }

    /// Shows the script's zoom while it holds the player's input; the player's own zoom comes back after.
    fn follow_script_zoom(&mut self, view: (u32, u32)) {
        let want = self.script.as_ref().filter(|rt| rt.host.user_locked).and_then(|rt| rt.host.camera.zoom);
        if want == self.scene_zoom.map(|(z, _)| z) {
            return;
        }
        let own = self.scene_zoom.map_or_else(|| self.zoom_goal.map_or(self.cam.zoom, |g| g.zoom), |(_, own)| own);
        self.scene_zoom = want.map(|z| (z, own));
        self.zoom_to(view, None, want.unwrap_or(own));
    }

    fn step_zoom(&mut self, view: (u32, u32), dt: f32) {
        let (lo, hi) = self.zoom_range(view);
        let Some(g) = self.zoom_goal else {
            let z = self.cam.zoom.clamp(lo, hi);
            if z != self.cam.zoom {
                set_zoom(&mut self.cam, view, None, z);
            }
            return;
        };
        let goal = g.zoom.clamp(lo, hi);
        let k = 1.0 - (-ZOOM_RATE * dt.max(0.0)).exp();
        let mut z = self.cam.zoom + (goal - self.cam.zoom) * k;
        if (goal - z).abs() <= goal * 0.002 {
            z = goal;
            self.zoom_goal = None;
        }
        let zooming_out = z < self.cam.zoom;
        set_zoom(&mut self.cam, view, g.anchor, z);
        if zooming_out {
            let map = (self.scene.backdrop.width, self.scene.backdrop.height);
            // The last step snaps the zoom; finish the centring with it.
            recentre_small_level(&mut self.cam, map, view, if self.zoom_goal.is_none() { 1.0 } else { k });
        }
    }

    fn sync_scene_campaign_money(&mut self) {
        self.scene.campaign_money = self.campaign_money.map(|base| {
            base.saturating_add(self.session_purse_delta())
                .saturating_sub(self.scene.actions.purse)
        });
    }

    fn set_campaign_money(&mut self, flow: &GameFlow) {
        self.campaign_money = flow
            .in_campaign
            .then(|| flow.campaign.as_ref().map(|c| c.money))
            .flatten();
        self.sync_scene_campaign_money();
    }

    /// Net money delta accumulated during the current mission (script `ConfiscateMoney` +
    /// synced/pending thefts minus thrown purses).
    fn session_purse_delta(&self) -> i32 {
        if let Some(rt) = self.script.as_ref() {
            let pending: i32 = self
                .scene
                .actions
                .stolen
                .iter()
                .map(|&(sprite, amount)| {
                    rt.host
                        .world
                        .entities
                        .iter()
                        .find(|e| e.sprite == Some(sprite))
                        .filter(|e| e.money > 0)
                        .map_or(amount, |e| e.money)
                })
                .sum();
            rt.host.purse.saturating_add(pending)
        } else {
            self.scene.actions.purse
        }
    }

    /// True if Robin can arm/throw a money purse (`FUN_00456d20`): requires
    /// `campaign.money + session_purse_delta >= 50` in campaign missions; unrestricted standalone.
    fn can_afford_purse(&self) -> bool {
        self.campaign_money
            .is_none_or(|m| m.saturating_add(self.session_purse_delta()) >= rhviewer::actions::PURSE_COST)
    }

    fn update_music(&mut self, audio: &mut Audio) {
        self.music.update(&self.scene, self.script.as_ref(), self.sim_tick, audio);
    }

    fn sync_hud(&mut self, sys: &TextSystem) {
        let tick = self.tick();
        self.sync_scene_campaign_money();
        self.sel.heroes.retain(|&h| self.scene.hero_in_play(h));
        let purse_ok = self.can_afford_purse();
        self.hud.purse_available = purse_ok;
        // The band's money (`"Money: £%i"`, `FUN_004c8140`): campaign counter 1 plus this mission's
        // takings and thrown purses.
        self.hud.money = self.campaign_money.unwrap_or(0).saturating_add(self.session_purse_delta()).max(0);
        // Money gained (campaign value 1 raised, `0x450bc7` / `0x452111`).
        let gained = self.jingle_money.replace(self.hud.money).is_some_and(|before| self.hud.money > before);
        if gained && self.sim_tick > 0 {
            self.jingles.push(jingle::MONEY);
        }
        self.hud.victory_reached = self.script.as_ref().is_some_and(|rt| rt.host.victory.reached);
        self.hud.leave_mission = self.script.as_ref().is_some_and(|rt| rt.host.victory.leave_button);
        if self.armed == Some(Order::ThrowPurse) && !purse_ok {
            self.armed = None;
        }
        self.sync_script_selection();
        self.consume_script_ui(sys);
        self.hud.sync_from_scene(&self.scene, &self.sel.heroes, tick);
        for slot in 0..self.hud.heroes.len() {
            let (hp, max) = game::hero_health(&self.scene, self.script.as_ref(), self.hud.heroes[slot].sprite_idx);
            self.hud.set_hero_health(slot, hp, max);
        }
        self.hud.paused = self.paused;
        self.hud.speed = self.speed as f32;
        let q = &self.quick_actions;
        self.hud.sync_quick_actions(|h| q.icons(h, &self.scene), q.planning(), q.any_first(), q.is_playing());
        self.hud.crouching = self.sel.heroes.first().is_some_and(|&h| self.scene.crouched(h));
        if let Some(rt) = self.script.as_ref() {
            self.hud.sync_objectives(&rt.host.objectives, sys);
        }
        self.scene.actions.selected.clone_from(&self.sel.heroes);
        self.sync_item_stances();
        if let Some((bearer, target)) = self.hud.shield_aim
            && (self.armed != Some(Order::Shield)
                || self.scene.armed_hero(&self.sel.heroes, Order::Shield) != Some(bearer)
                || !self.scene.hero_in_play(target))
        {
            self.hud.shield_aim = None;
        }
        self.hud.sync_action_slots(&self.scene, &self.sel.heroes, self.armed);
        self.hud.ui_scale = self.ui_scale;
        self.scene.set_pick_zoom(self.cam.zoom);
        if self.popup_open() || self.input_locked() {
            // A modal popup or a locked input takes the clicks: the plain arrow, not a context cursor of
            // the map under it **[eng]**.
            self.hud.cursor = rhviewer::ui::CursorKind::Default;
            return;
        }
        self.hud.update_cursor_for_scene(
            &self.scene,
            &self.cam,
            tick,
            &self.sel.heroes,
            self.armed,
            self.shift_held,
            self.ctrl_held,
        );
        if self.go_behind_house_held && !self.hud.hits_ui(self.hud.mouse_pos.0, self.hud.mouse_pos.1) {
            let p = self.to_map(self.hud.mouse_pos.0 * self.ui_scale, self.hud.mouse_pos.1 * self.ui_scale);
            self.hud.cursor = game::behind_cursor(&self.scene, &self.sel.heroes, p, self.hud.cursor);
        }
    }

    /// The script holds the player's input (`RecordLockUser`, dispatcher `+0x23`, `0x546ba4`).
    fn input_locked(&self) -> bool {
        self.script.as_ref().is_some_and(|rt| rt.host.user_locked)
    }

    /// An armed action goes with the hero it was armed for: selecting another one, or him again, puts it away [eng].
    fn select_hero(&mut self, h: usize, add: bool, tick: u64) {
        let picked = self.sel.pick(h, add);
        if !(add && picked) {
            self.disarm();
        }
        if picked {
            self.gameplay_audio.on_hero_selected(&self.scene, h, tick);
        }
    }

    fn disarm(&mut self) {
        self.armed = None;
        self.hud.shield_aim = None;
    }

    /// `h` himself has the armed action, and cannot be its target.
    fn armed_on(&self, h: usize) -> bool {
        self.armed.is_some_and(|o| {
            self.scene.armed_hero(&self.sel.heroes, o) == Some(h)
                && !(o == Order::Heal && self.scene.can_order(h, o, h).is_ok())
        })
    }

    fn select_all(&mut self, tick: u64) {
        self.sel.heroes = self.scene.heroes();
        if let Some(&h) = self.sel.heroes.first() {
            self.gameplay_audio.on_hero_selected(&self.scene, h, tick);
        }
    }

    fn apply_hud(&mut self, a: &UiAction, view: (u32, u32), add: bool) {
        use UiAction::*;

        match *a {
            // His portrait again only puts the action away.
            SelectHero(h) if !add && self.armed_on(h) => self.disarm(),
            MoveCamera(x, y) => self.cam = game::camera_on(&self.scene, view, self.cam.zoom, (x, y)),
            ZoomDelta(d) => self.zoom_by(view, None, 1.0 + d),
            SelectHero(h) if self.armed == Some(Order::Shield) && self.hud.shield_aim.is_none() => {
                self.pick_shield_target(Some(h));
            }
            SelectHero(h) if self.armed == Some(Order::Heal) => {
                self.armed = None;
                self.fire_armed(Order::Heal, h);
            }
            SelectHero(h) => {
                // A portrait selection of a current member also posts camera message 0x13
                // (0x5465ec..0x54662d). Shift uses the separate group toggle path.
                if !add && self.sel.heroes.contains(&h) {
                    self.cam = game::camera_on(&self.scene, view, self.cam.zoom, self.scene.feet_of(h));
                }
                self.select_hero(h, add, self.tick());
            }
            SelectAllHeroes => {
                self.select_all(self.tick());
            }
            SetCrouch(c) => self.crouch(c),
            // Leave button after a victory (`0x510a8b`): the same "leave now?" question.
            LeaveMission => {
                if let Some(rt) = self.script.as_mut() {
                    rt.host.victory.press_leave();
                }
            }
            // Horn (`0x510845`): msg 1 without a hero, slot 0 = every hero's first QuickAction [bin].
            // While planning it only leaves plan mode **[eng]**; planning starts from the top-right
            // `[285]` button (`0x510891`, `PlanQuickAction(None)`).
            SoundHorn => {
                if self.quick_actions.planning().is_some() {
                    self.quick_actions.end_plan();
                } else {
                    self.launch_quick_actions(None, 0);
                }
            }
            LaunchQuickAction(h, slot) => self.launch_quick_actions(h, slot),
            ClearQuickAction(h, slot) => self.quick_actions.clear_slot(h, slot),
            PlanQuickAction(Some(slot)) => self.quick_actions.plan_slot(slot),
            PlanQuickAction(None) => {
                self.quick_actions.plan_key(&self.sel.heroes);
            }
            CloverRevive(h) => {
                // `FUN_004a05a0` (bark `E19`) then the portrait slides back (`FUN_005d7530`).
                if self.scene.clover_revive(h) {
                    self.known_lucky.remove(&h);
                    self.queue_clover_bark(h);
                }
            }
            CallReinforcement(h) => {
                if self.scene.reinforce.call(h, self.sim_tick) {
                    self.jingles.push(jingle::REINFORCEMENT);
                }
            }
            ArmActionSlot(slot) => self.arm_slot(slot),
            ArmHeroSlot(h, slot) => self.arm_hero_slot(h, slot),
            DisarmHeroSlot(h) => {
                self.armed = None;
                if self.quick_actions.planning().is_none() && !self.scene.ai.has_opponents(&self.scene, h) {
                    self.scene.cancel_item_stance(h);
                }
            }
            CenterOnHero(h) => {
                if !self.sel.heroes.contains(&h) {
                    self.sel.pick(h, add);
                }
                let f = self.scene.feet_of(h);
                self.cam = game::camera_on(&self.scene, view, self.cam.zoom, f);
            }
            _ => {}
        }
    }

    /// HUD events 0x16 / 0x17 and the item-mode cancel `FUN_004dce20` around the stance items
    /// (`Scene::item_stance`: disguise, listen, leg-up) [bin]:
    /// - entering a stance while selected with others leaves him selected alone (`0x546367`: msg
    ///   0x12, then 0xd = select only him, `0x4dc331`);
    /// - a selection of more than one hero cancels every selected hero's item mode (`0x4dc0d1`
    ///   loop over `FUN_004dce20`), so he leaves the stance;
    /// - arming another item on a selected hero in a stance cancels his mode (`0x4dcfd0`, skipped
    ///   while planning: HUD `+0x20`).
    fn sync_item_stances(&mut self) {
        let heroes = self.scene.heroes();
        let stances: BTreeMap<usize, Order> =
            heroes.iter().filter_map(|&h| self.scene.item_stance(h).map(|o| (h, o))).collect();
        if let Some((before, sel_before)) = self.stance_watch.take() {
            for &h in stances.keys().filter(|h| !before.contains_key(h)) {
                if self.sel.heroes.contains(&h) && self.sel.heroes.len() > 1 {
                    self.sel.heroes = vec![h];
                    self.sel.cancel_drag();
                }
            }
            let mut now_sel = self.sel.heroes.clone();
            now_sel.sort_unstable();
            if now_sel.len() > 1 && now_sel != sel_before {
                for &h in &self.sel.heroes {
                    self.scene.cancel_item_stance(h);
                }
            }
            if let Some(o) = self.armed
                && self.quick_actions.planning().is_none()
            {
                for &h in &self.sel.heroes {
                    if stances.get(&h).is_some_and(|&s| s != o) {
                        self.scene.cancel_item_stance(h);
                    }
                }
            }
        }
        let stances = heroes.iter().filter_map(|&h| self.scene.item_stance(h).map(|o| (h, o))).collect();
        let mut sel = self.sel.heroes.clone();
        sel.sort_unstable();
        self.stance_watch = Some((stances, sel));
    }

    // A repeated left press has no message (+0xd8, 0x5daa89). The slot hotkey
    // resends the same mode (0x5461f2), skipping cancel at 0x4dd0fb.
    fn stance_slot_active(&self, h: usize, order: Order) -> bool {
        self.quick_actions.planning().is_none() && self.scene.item_stance(h) == Some(order)
    }

    fn arm_hero_slot(&mut self, h: usize, slot: usize) {
        let Some(order) = self.scene.slot_order(h, slot) else {
            eprintln!("action {} is not available for {}", slot + 1, self.scene.sprites[h].label);
            return;
        };
        if order == Order::Shield
            && self.quick_actions.planning().is_none()
            && self.lower_active_shield(h)
        {
            return;
        }
        if self.stance_slot_active(h, order) {
            return;
        }
        if order == Order::ThrowPurse && !self.can_afford_purse() {
            eprintln!("not enough money to throw a purse (need £{})", rhviewer::actions::PURSE_COST);
            if self.armed == Some(Order::ThrowPurse) {
                self.armed = None;
            }
            return;
        }
        if let Some(pos) = self.sel.heroes.iter().position(|&x| x == h) {
            let lead_already = self.scene.armed_hero(&self.sel.heroes, order) == Some(h);
            if self.armed == Some(order) && lead_already {
                self.armed = None;
                return;
            }
            let x = self.sel.heroes.remove(pos);
            self.sel.heroes.insert(0, x);
        } else {
            // His panel, his action: the others are let go [eng].
            self.sel.heroes = vec![h];
        }
        self.sel.cancel_drag();
        self.hud.shield_aim = None;
        self.armed = Some(order);
    }

    /// A stroke begun on an enemy, or right beside him, opens the fight: the first selected hero who can strike him, and
    /// him. Any other drag stays a pan or a formation line [eng].
    fn opening_stroke(&self, p: (f32, f32), tick: u64) -> Option<(usize, usize)> {
        const BESIDE: f32 = 20.0;
        let foe = |v: usize| self.scene.is_hostile_npc(v) && !self.scene.is_down(v) && !self.scene.is_blipped(v);
        let v = game::pick_npc(&self.scene, p, tick).filter(|&v| foe(v)).or_else(|| {
            let near = game::character_near(&self.scene, p, BESIDE, tick)?;
            foe(near).then_some(near)
        })?;
        let h = self.sel.heroes.iter().copied().find(|&h| self.scene.can_order(h, Order::Sword, v).is_ok())?;
        Some((h, v))
    }

    // 0x4e1a8d..0x4e1edf classifies the same stroke for each selected
    // fighter, using that actor's facing and first opponent.
    // `opens`: the enemy the stroke was begun on outside a fight [eng].
    fn combat_stroke(&mut self, points: &[(f32, f32)], opens: Option<usize>, tick: u64) -> bool {
        use rhviewer::actions::sword::{SwordDrag, combat_drag};
        let mut consumed = false;
        for &hero in &self.sel.heroes {
            let opponent = self.scene.ai.first_opponent(&self.scene, hero);
            let Some(target) = opponent.or(opens.filter(|&v| self.scene.can_order(hero, Order::Sword, v).is_ok())) else { continue };
            let Some(motion) = self.scene.sprites[hero].motion.as_deref() else { continue };
            // He turns to a new enemy first.
            let dir = if opponent.is_some() { motion.dir } else { self.scene.facing_to(hero, target) };
            match combat_drag(points, rhviewer::anim::dir_vector(dir)) {
                SwordDrag::Click => continue,
                SwordDrag::Ignore => {}
                SwordDrag::Strike(slot) => {
                    let ok = self.scene.order_sword_strike(hero, target, slot).is_ok();
                    self.gameplay_audio.on_hero_order(&self.scene, hero, Order::Sword, ok, tick);
                }
            }
            consumed = true;
        }
        consumed
    }

    fn empty_ground(&self, p: (f32, f32), tick: u64) -> bool {
        game::pick_character(&self.scene, p, tick).is_none()
            && self.scene.target_at_tick(p, tick).is_none()
            && self.scene.scroll_at_tick(p, tick).is_none()
            && self.scene.bonus_at_tick(p, tick).is_none()
            && self.scene.door_at(p).is_none()
            && self.scene.locked_door_frame_at(p).is_none()
            && game::movement_pick(&self.scene, &self.sel.heroes, p) == game::MovePick::Ground
    }

    fn lower_active_shield(&mut self, h: usize) -> bool {
        if !self.scene.shield_raised(h) {
            return false;
        }
        self.armed = None;
        self.quick_actions.abort(h);
        self.scene.lower_shield(h);
        true
    }

    fn arm_slot(&mut self, slot: usize) {
        let order = self.sel.heroes.iter().find_map(|&h| self.scene.slot_order(h, slot));
        if order == Some(Order::Shield)
            && self.quick_actions.planning().is_none()
            && let Some(h) = self.scene.armed_hero(&self.sel.heroes, Order::Shield)
            && self.lower_active_shield(h)
        {
            return;
        }
        if let Some(o) = order
            && let Some(h) = self.scene.armed_hero(&self.sel.heroes, o)
            && self.stance_slot_active(h, o)
        {
            return;
        }
        if order == Some(Order::ThrowPurse) && !self.can_afford_purse() {
            eprintln!("not enough money to throw a purse (need £{})", rhviewer::actions::PURSE_COST);
            if self.armed == Some(Order::ThrowPurse) {
                self.armed = None;
            }
            return;
        }
        if order.is_none() {
            eprintln!("action {} is not available for the selected heroes", slot + 1);
        }
        self.sel.cancel_drag();
        self.hud.shield_aim = None;
        self.armed = if order == self.armed { None } else { order };
    }

    fn fire_armed(&mut self, order: Order, v: usize) {
        let Some(h) = self.scene.armed_hero(&self.sel.heroes, order) else { return };
        if self.plan_or_direct(QuickCommand::Action { hero: h, order, target: v }) {
            return;
        }
        let result = self.scene.order_action(h, order, v);
        self.gameplay_audio.on_hero_order(&self.scene, h, order, result.is_ok(), self.tick());
        if let Err(e) = result {
            eprintln!("{order:?}: {e}");
        }
    }

    fn fire_armed_target(&mut self, order: Order, ti: usize) {
        let Some(h) = self.scene.armed_hero(&self.sel.heroes, order) else { return };
        if self.plan_or_direct(QuickCommand::ShootTarget { hero: h, order, target: ti }) {
            return;
        }
        let sprite = self.scene.world.targets.targets.get(ti).and_then(|t| t.sprite);
        let r = sprite.map_or(Err("not a target"), |s| self.scene.order_aim_target(h, order, s));
        self.gameplay_audio.on_hero_order(&self.scene, h, order, r.is_ok(), self.tick());
        if let Err(e) = r {
            eprintln!("{order:?} at target: {e}");
        }
    }

    // 0x4e0fe3..0x4e1021: a miss keeps the picker active. Portraits can
    // supply the same PC directly (0x4e1861).
    fn pick_shield_target(&mut self, target: Option<usize>) {
        let Some(hero) = self.scene.armed_hero(&self.sel.heroes, Order::Shield) else { return };
        self.armed = Some(Order::Shield);
        self.hud.shield_aim = target.filter(|&t| self.scene.hero_in_play(t)).map(|t| (hero, t));
    }

    fn fire_armed_at(&mut self, order: Order, p: (f32, f32)) {
        let Some(h) = self.scene.armed_hero(&self.sel.heroes, order) else { return };
        if order == Order::Shield {
            let Some((_, target)) = self.hud.shield_aim.take().filter(|&(b, _)| b == h) else {
                self.pick_shield_target(game::pick_hero(&self.scene, p, self.tick()));
                return;
            };
            // 0x4e1026, 0x4e122e: only the aim click posts or plans the order.
            if let Some(ok) = self.plan_or_run(QuickCommand::Protect { hero: h, target, at: p }) {
                self.gameplay_audio.on_hero_order(&self.scene, h, order, ok, self.tick());
            }
            return;
        }
        if self.plan_or_direct(QuickCommand::ActionAt { hero: h, order, at: p }) {
            return;
        }
        if order == Order::ThrowPurse && !self.can_afford_purse() {
            eprintln!("not enough money to throw a purse (need £{})", rhviewer::actions::PURSE_COST);
            self.gameplay_audio.on_hero_order(&self.scene, h, order, false, self.tick());
            return;
        }
        let r = if order.targets_ground() { self.scene.order_at(h, order, p) } else { self.scene.order_action(h, order, h) };
        self.gameplay_audio.on_hero_order(&self.scene, h, order, r.is_ok(), self.tick());
        if let Err(e) = r {
            eprintln!("{order:?}: {e}");
        }
    }

    fn crouch(&mut self, crouch: bool) {
        for h in self.sel.heroes.clone() {
            // 0x4d2228 stores type 1. The body check belongs to execution.
            if self.plan_or_direct(QuickCommand::Crouch { hero: h, crouch }) {
                continue;
            }
            if let Err(e) = self.scene.order_crouch(h, crouch) {
                eprintln!("{}: {e}", self.scene.sprites[h].label);
            }
        }
    }

    /// A gamepad command (`input::gamepad`) **[eng]**. Gated like the keys it stands beside: nothing
    /// under a popup (the pad's A / B work there as click / Esc), and under a script lock only pause
    /// and the pause menu.
    fn pad_command(&mut self, cmd: PadCommand) -> Option<UiAction> {
        if self.popup_open() {
            return None;
        }
        let tick = self.tick();
        match cmd {
            PadCommand::TogglePause => {
                self.paused = !self.paused;
                self.hud.paused = self.paused;
            }
            PadCommand::OpenPauseMenu => return Some(UiAction::OpenPauseMenu),
            _ if self.input_locked() => {}
            PadCommand::CycleHero(step) => self.cycle_hero(step, tick),
            PadCommand::CycleActionSlot => self.cycle_action_slot(),
            PadCommand::SelectAll => self.select_all(tick),
            PadCommand::ToggleCrouch => {
                let any_crouched = self.sel.heroes.iter().any(|&h| self.scene.crouched(h));
                self.crouch(!any_crouched);
            }
            PadCommand::PlanQuickAction => {
                self.quick_actions.plan_key(&self.sel.heroes);
            }
            PadCommand::LaunchQuickActions { all } => {
                let lead = self.sel.heroes.first().copied().filter(|_| !all);
                self.launch_quick_actions(lead, 0);
            }
            PadCommand::ClearQuickActions => self.quick_actions.clear_all(None),
            PadCommand::Speed(step) => self.change_speed(step),
            PadCommand::Rewind => return Some(UiAction::Rewind),
        }
        self.sel.append = false;
        self.quick_actions.settle();
        None
    }

    /// Select the hero before / after the lead selected one, alone (none selected: the first or last).
    fn cycle_hero(&mut self, step: i32, tick: u64) {
        let heroes = self.scene.heroes();
        if heroes.is_empty() {
            return;
        }
        let n = heroes.len() as i32;
        let at = self.sel.heroes.first().and_then(|h| heroes.iter().position(|x| x == h));
        let next = match at {
            Some(i) => (i as i32 + step).rem_euclid(n),
            None if step < 0 => n - 1,
            None => 0,
        };
        self.select_hero(heroes[next as usize], false, tick);
    }

    /// Arm the next action slot (1..3) that the selection has after the armed one; past the last, disarm.
    fn cycle_action_slot(&mut self) {
        let slot_order = |s: &Self, slot| s.sel.heroes.iter().find_map(|&h| s.scene.slot_order(h, slot));
        let current = self.armed.and_then(|o| (0..3).find(|&slot| slot_order(self, slot) == Some(o)));
        let from = current.map_or(0, |c| c + 1);
        self.disarm();
        if let Some(slot) = (from..3).find(|&slot| slot_order(self, slot).is_some()) {
            self.arm_slot(slot);
        }
    }

    // Focus changes and modal screens can take the release belonging to a map press.
    fn cancel_play_input(&mut self) {
        self.hud.cancel_mouse_press();
        self.sel.press = None;
        self.sel.cancel_drag();
        self.clicks = ClickTracker::default();
        self.sel.ground_clicks = ClickTracker::default();
        self.sel.queue_held = false;
        self.ui_press = false;
        self.go_behind_house_held = false;
    }

    fn run_cheat(&mut self, line: &str, flow: &mut GameFlow, dbg: &mut Debug) -> cheats::CheatResult {
        let in_hq = flow.in_hq();
        let mission = flow.mission.clone();
        let campaign = if flow.in_campaign { flow.campaign.as_mut() } else { None };
        let mut ctx = cheats::CheatCtx {
            scene: &mut self.scene,
            script: self.script.as_mut(),
            campaign,
            mission: mission.as_deref(),
            in_hq,
            obstacles: &mut dbg.opts.overlay,
        };
        let r = cheats::execute(line, &mut ctx);
        if r.campaign_changed {
            flow.campaign_dirty = true;
        }
        r
    }

    fn cheat_toggles(&self, dbg: &Debug) -> Vec<(cheats::Cheat, bool)> {
        cheats::CHEAT_INFO
            .iter()
            .filter_map(|i| cheats::toggle_state(i.cheat, &self.scene, dbg.opts.overlay).map(|on| (i.cheat, on)))
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_event(
        &mut self,
        ev: &Event,
        sys: &TextSystem,
        dbg: &mut Debug,
        mods: Mod,
        now_ms: u64,
        view: (u32, u32),
        bindings: &InputBindings,
    ) -> Option<UiAction> {
        if matches!(ev, Event::Window { win_event: sdl3::event::WindowEvent::FocusLost, .. }) {
            self.cancel_play_input();
            self.dialog_press = None;
            return None;
        }
        let r = self.handle_event_inner(ev, sys, dbg, mods, now_ms, view, bindings);
        // A planned click ends plan mode once all its orders are stored (HUD msg 6 after the slot
        // setter) [bin]: one event is one click, so a group order fills every selected hero's
        // slot before this runs.
        self.sel.append = false;
        self.quick_actions.settle();
        r
    }

    /// The pointer over the dialogue box buttons: the button released where it was pressed.
    fn dialog_pointer(&mut self, ev: &Event) -> Option<usize> {
        let hit = dialogue_menu::hit;
        match *ev {
            Event::MouseMotion { x, y, .. } => self.dialog_mouse = (x, y),
            Event::MouseButtonDown { mouse_btn: MouseButton::Left, x, y, .. } => {
                self.dialog_mouse = (x, y);
                self.dialog_press = self.dialog_box.and_then(|b| hit(b, x, y));
            }
            Event::MouseButtonUp { mouse_btn: MouseButton::Left, x, y, .. } => {
                let button = self.dialog_box.and_then(|b| hit(b, x, y));
                return button.filter(|_| self.dialog_press.take() == button);
            }
            _ => {}
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_event_inner(
        &mut self,
        ev: &Event,
        sys: &TextSystem,
        dbg: &mut Debug,
        mods: Mod,
        now_ms: u64,
        view: (u32, u32),
        bindings: &InputBindings,
    ) -> Option<UiAction> {
        use Event::*;

        // The HUD and the popups live in the logical coordinates of the scaled UI; the map keeps
        // window pixels (`ev`).
        let map_ev = ev;
        let ui_ev = scale_event(ev, self.ui_scale);
        let ev = &ui_ev;
        // The drawn cursor (`Hud::draw`) sits at `hud.mouse_pos`: follow the pointer here, before
        // the modal popups below swallow the event, so it never freezes under a popup **[eng]**.
        self.hud.track_pointer(ev);
        if self.victory_prompt_open() {
            match *ev {
                KeyDown { keycode: Some(Keycode::Return | Keycode::KpEnter | Keycode::Y), repeat: false, .. } => {
                    self.answer_victory_prompt(true)
                }
                KeyDown { keycode: Some(Keycode::Escape | Keycode::N), repeat: false, .. } => {
                    self.answer_victory_prompt(false)
                }
                _ => {
                    if let Some(button) = self.dialog_pointer(ev) {
                        self.answer_victory_prompt(button == 0);
                    }
                }
            }
            self.cancel_play_input();
            return None;
        }
        if self.popup_open() {
            let close_on_click = matches!(
                ev,
                MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    ..
                }
            );
            let release_pending = close_on_click || self.ui_press || self.sel.press.is_some() || self.sel.pan_from.is_some();
            if matches!(
                ev,
                KeyDown {
                    keycode: Some(Keycode::Return | Keycode::KpEnter | Keycode::Space | Keycode::Escape),
                    repeat: false,
                    ..
                } | MouseButtonDown { mouse_btn: MouseButton::Left, .. }
            ) {
                if self.script.as_ref().is_some_and(|rt| rt.popup().is_some()) {
                    if let Some(rt) = self.script.as_mut() {
                        rt.close_popup();
                    }
                    self.stop_dialog_voice = true;
                } else {
                    // Dialogue menu (`RHMenuDialogue`): the Skip / End icon buttons; keys stand in
                    // for them (Escape ends the dialogue) **[eng]**.
                    let button = match *ev {
                        KeyDown { keycode: Some(Keycode::Escape), .. } => Some(1),
                        KeyDown { .. } => Some(0),
                        MouseButtonDown { x, y, .. } => match self.dialog_box {
                            Some(b) => dialogue_menu::hit(b, x, y),
                            None => Some(0),
                        },
                        _ => None,
                    };
                    match button {
                        Some(0) => self.dialogue_skip_line(),
                        Some(_) => self.dialogue_end(),
                        None => {}
                    }
                }
            }
            self.dialog_pointer(ev);
            self.cancel_play_input();
            self.ui_press = release_pending;
            return None;
        }
        // `RecordLockUser` (#54): the mouse does nothing (`0x517900`, `0x5460ee`), of the keys only quick
        // save, quick load and the menu work (`0x517af0`..`0x517dc6`); the selection stays [bin]. Pause and
        // the debug keys work as well **[eng]**.
        let locked = self.input_locked();
        if locked {
            self.cancel_play_input();
            // The epilogue's 11 TOTO PCs and Robin are actors, not heroes to select **[eng]**.
            if self.scene.mission_name.eq_ignore_ascii_case(rhviewer::campaign::OUTRO_FILE) {
                self.sel.heroes.clear();
                self.armed = None;
            }
            let works = match *ev {
                MouseButtonDown { .. } | MouseButtonUp { .. } | MouseWheel { .. } => false,
                KeyDown { keycode: Some(Keycode::Escape), .. } => true,
                KeyDown { keycode: Some(Keycode::Space), .. } => !shift_held(mods),
                KeyDown { keycode, scancode, .. } => {
                    keycode.is_some_and(|k| dbg.keys && debug_key(k, shift_held(mods)))
                        || matches!(
                            scancode.and_then(|sc| bindings.action_for(sc)),
                            Some(BindAction::QuickSave | BindAction::QuickLoad)
                        )
                }
                _ => true,
            };
            if !works {
                return None;
            }
        }
        if !locked
            && matches!(ev, KeyDown { keycode: Some(Keycode::Escape), repeat: false, .. })
            && (self.armed.is_some()
                || self.hud.show_walk_overlay
                || self.hud.show_enemy_fov
                || !self.sel.heroes.is_empty())
        {
            self.sel.cancel_drag();
            if self.armed.take().is_some() {
                return None;
            }
            if self.hud.show_walk_overlay || self.hud.show_enemy_fov {
                self.hud.show_walk_overlay = false;
                self.hud.show_enemy_fov = false;
                return None;
            }
            self.sel.heroes.clear();
            return None;
        }
        let add = shift_held(mods);
        self.shift_held = add;
        self.ctrl_held = ctrl_held(mods);
        self.hud.ui_scale = self.ui_scale;
        if let MouseWheel { y, mouse_x, mouse_y, .. } = *ev
            && self.hud.wheel_portraits(mouse_x, mouse_y, y)
        {
            return None;
        }
        if matches!(ev, MouseButtonDown { .. } | KeyDown { .. })
            && !matches!(ev, MouseButtonDown { mouse_btn: MouseButton::Left, x, y, .. }
                if !self.hud.hits_interactive(sys, *x, *y))
        {
            self.sel.ground_clicks = ClickTracker::default();
        }
        if let Some(a) = self.hud.handle_event(ev, sys) {
            if matches!(a, UiAction::OpenPauseMenu | UiAction::OpenCampaignMap) {
                return Some(a);
            }
            self.apply_hud(&a, view, add);
            if matches!(ev, MouseButtonUp { .. }) {
                self.ui_press = false;
            }
            return None;
        }
        match *ev {
            MouseButtonDown { mouse_btn: MouseButton::Right, x, y, .. }
            | MouseButtonUp { mouse_btn: MouseButton::Right, x, y, .. }
                if self.hud.hits_interactive(sys, x, y) =>
            {
                if !self.sel.middle_pan {
                    self.sel.cancel_drag();
                }
                return None;
            }
            MouseButtonDown { mouse_btn: MouseButton::Left, x, y, .. } if self.hud.hits_interactive(sys, x, y) => {
                self.ui_press = true;
                return None;
            }
            MouseButtonUp { mouse_btn: MouseButton::Left, .. } if self.ui_press => {
                self.ui_press = false;
                self.sel.press = None;
                return None;
            }
            _ => {}
        }
        let ev = map_ev;
        let tick = self.tick();
        self.scene.set_pick_zoom(self.cam.zoom);
        match *ev {
            KeyDown { scancode: Some(Scancode::V), repeat: false, .. }
                if bindings.action_for(Scancode::V).is_none() => self.sel.queue_held = true,
            KeyUp { scancode: Some(Scancode::V), .. } => self.sel.queue_held = false,
            KeyDown { keycode: Some(k), repeat: false, .. } if dbg.keys && debug_key(k, add) => match k {
                Keycode::F1 => dbg.opts.overlay = !dbg.opts.overlay,
                Keycode::G => dbg.graph = !dbg.graph,
                Keycode::L => dbg.opts.labels = !dbg.opts.labels,
                Keycode::O => {
                    self.renderer.outlines = !self.renderer.outlines;
                    self.renderer.occluded_outlines = self.renderer.outlines;
                }
                Keycode::M => self.renderer.occlusion = !self.renderer.occlusion,
                Keycode::N => self.renderer.lighting = !self.renderer.lighting,
                Keycode::F7 | Keycode::F8 => {
                    if let Some(rt) = self.script.as_mut() {
                        rt.host.outcome = Some(if k == Keycode::F7 { Outcome::Victory } else { Outcome::Defeat });
                    }
                }
                _ => {}
            },
            KeyDown { keycode: Some(Keycode::Space), scancode, repeat: false, .. }
                if scancode
                    .and_then(|sc| bindings.action_for(sc))
                    .is_none_or(|a| a == BindAction::StartQuickActions) =>
            {
                if add {
                    self.launch_quick_actions(None, 0);
                } else {
                    // Only the clock stops: selecting and giving orders still work [eng].
                    self.paused = !self.paused;
                    self.hud.paused = self.paused;
                }
                return None;
            }
            KeyDown { keycode: Some(Keycode::F6), scancode, repeat: false, .. }
                if scancode.and_then(|sc| bindings.action_for(sc)).is_none() =>
            {
                return Some(UiAction::Rewind);
            }
            KeyDown { keycode: Some(Keycode::Pause), repeat: false, .. } => {
                self.paused = !self.paused;
                self.hud.paused = self.paused;
                return None;
            }
            // By key position, so the two keys beside P work on any layout **[eng]**.
            KeyDown { scancode: Some(sc @ (Scancode::LeftBracket | Scancode::RightBracket)), repeat: false, .. }
                if bindings.action_for(sc).is_none() =>
            {
                self.change_speed(if sc == Scancode::RightBracket { 1 } else { -1 });
                return None;
            }
            KeyDown { keycode: Some(Keycode::Tab), scancode, repeat: false, .. }
                if scancode.and_then(|sc| bindings.action_for(sc)).is_none() =>
            {
                self.hud.show_walk_overlay = !self.hud.show_walk_overlay;
                return None;
            }
            KeyUp { scancode: Some(sc), .. }
                if bindings.action_for(sc) == Some(BindAction::GoBehindHouse) =>
            {
                self.go_behind_house_held = false;
            }
            KeyDown { scancode: Some(sc), repeat: false, .. }
                if bindings.action_for(sc).is_some() =>
            {
                let act = bindings.action_for(sc).unwrap();
                match act {
                    BindAction::QuickSave => return Some(UiAction::SaveSlot(SaveSlot::Quicksave)),
                    BindAction::QuickLoad => return Some(UiAction::LoadSlot(SaveSlot::Quicksave)),
                    // `FUN_00513ff0`: plan the first free slot, or the next slot while planning.
                    BindAction::SaveQuickAction => {
                        self.quick_actions.plan_key(&self.sel.heroes);
                    }
                    // Msg 1 without a hero, slot 0 (`0x518056`) [bin].
                    BindAction::StartQuickActions => self.launch_quick_actions(None, 0),
                    // Msg 4 without a hero: all three slots of everyone (`0x51809b`) [bin].
                    BindAction::ClearQuickActions => self.quick_actions.clear_all(None),
                    BindAction::GoBehindHouse => self.go_behind_house_held = true,
                    BindAction::SelectAll => {
                        self.select_all(tick);
                    }
                    BindAction::UnselectAll => {
                        self.sel.heroes.clear();
                        self.armed = None;
                    }
                    a if a.hero_index().is_some() => {
                        let heroes = self.scene.heroes();
                        if let Some(&h) = a.hero_index().and_then(|i| heroes.get(i)) {
                            if !add && self.armed_on(h) {
                                self.disarm();
                            } else {
                                self.select_hero(h, add, tick);
                            }
                        }
                    }
                    BindAction::CrouchDown | BindAction::GetUp => {
                        self.crouch(act == BindAction::CrouchDown);
                    }
                    a if a.action_slot().is_some() => self.arm_slot(a.action_slot().unwrap()),
                    BindAction::ToggleMinimap => self.hud.show_minimap = !self.hud.show_minimap,
                    BindAction::DisplayFov if self.fov_toggle => self.hud.show_enemy_fov = !self.hud.show_enemy_fov,
                    BindAction::DisplayOutlines => {
                        self.renderer.outlines = !self.renderer.outlines;
                        self.renderer.occluded_outlines = self.renderer.outlines;
                    }
                    BindAction::ZoomIn => self.zoom_by(view, None, ZOOM_STEP),
                    BindAction::ZoomOut => self.zoom_by(view, None, 1.0 / ZOOM_STEP),
                    _ => {}
                }
            }
            KeyDown { keycode: Some(k), repeat: false, .. } => match k {
                Keycode::Return | Keycode::KpEnter => {
                    if let Some(rt) = self.script.as_mut() {
                        rt.close_popup();
                    }
                }
                Keycode::Plus | Keycode::Equals | Keycode::KpPlus => self.zoom_by(view, None, ZOOM_STEP),
                Keycode::Minus | Keycode::KpMinus => self.zoom_by(view, None, 1.0 / ZOOM_STEP),
                // Back to the default (zoomed-out) view; pressed there, to 1:1 pixels **[eng]**.
                Keycode::_0 => {
                    let (lo, hi) = self.zoom_range(view);
                    let current = self.zoom_goal.map_or(self.cam.zoom, |g| g.zoom);
                    let default = DEFAULT_ZOOM.clamp(lo, hi);
                    let z = if (current - default).abs() < 0.01 { 1.0 } else { default };
                    self.zoom_to(view, None, z)
                }
                _ => {}
            },
            MouseButtonDown { mouse_btn: MouseButton::Left, x, y, .. } => {
                self.sel.press = Some((x, y, x, y));
                let p = self.to_map(x, y);
                let plain = !add && self.armed.is_none() && self.empty_ground(p, tick);
                if !plain {
                    self.sel.ground_clicks = ClickTracker::default();
                }
            }
            MouseMotion { x, y, .. } if self.sel.press.is_some() => {
                if let Some(p) = self.sel.press.as_mut() {
                    (p.2, p.3) = (x, y);
                }
            }
            MouseButtonUp { mouse_btn: MouseButton::Left, x, y, .. } => {
                let (x0, y0, _, _) = self.sel.press.take()?;
                let p = self.to_map(x, y);
                let drag = (x - x0).abs() > 4.0 || (y - y0).abs() > 4.0;
                if drag || add || self.armed.is_some() || !self.empty_ground(p, tick) {
                    self.sel.ground_clicks = ClickTracker::default();
                } else if self.sel.ground_clicks.click(now_ms, x, y) {
                    self.sel.heroes.clear();
                    return None;
                }
                if drag {
                    if self.armed.is_some() { return None; }
                    let (a, b) = (self.to_map(x0.min(x), y0.min(y)), self.to_map(x0.max(x), y0.max(y)));
                    let inside: Vec<usize> = self
                        .scene
                        .heroes()
                        .into_iter()
                        .filter(|&i| {
                            let f = self.scene.sprites[i].pos;
                            (a.0..=b.0).contains(&(f.0 as f32)) && (a.1..=b.1).contains(&(f.1 as f32))
                        })
                        .collect();
                    if !add {
                        self.sel.heroes.clear();
                    }
                    let mut newly_selected = None;
                    for i in inside {
                        if !self.sel.heroes.contains(&i) {
                            if newly_selected.is_none() {
                                newly_selected = Some(i);
                            }
                            self.sel.heroes.push(i);
                        }
                    }
                    if let Some(h) = newly_selected {
                        self.gameplay_audio.on_hero_selected(&self.scene, h, tick);
                    }
                } else if let (Some(order), false) = (self.armed, self.sel.heroes.is_empty())
                    && (order.on_self() || order.targets_ground())
                {
                    self.armed = None;
                    self.fire_armed_at(order, p);
                } else if self.armed == Some(Order::Heal) && !self.sel.heroes.is_empty()
                    && let Some(v) = game::pick_hero(&self.scene, p, tick)
                {
                    self.armed = None;
                    self.fire_armed(Order::Heal, v);
                } else if let (Some(order), false, Some(v)) = (self.armed, self.sel.heroes.is_empty(), game::pick_npc(&self.scene, p, tick)) {
                    self.armed = None;
                    self.fire_armed(order, v);
                } else if let (Some(order), false) = (self.armed, self.sel.heroes.is_empty())
                    && let Some(ti) = self.scene.aim_target_at(order, p, tick)
                {
                    self.armed = None;
                    self.fire_armed_target(order, ti);
                } else if let Some((r, base)) = game::pick_hero(&self.scene, p, tick)
                    .and_then(|b| self.scene.legup_rider_for(&self.sel.heroes, b).map(|r| (r, b)))
                {
                    // Little John with his hands cupped: a selected jumper climbs onto them (`0x490f10`).
                    self.armed = None;
                    if !self.plan_or_direct(QuickCommand::Mount { hero: r, base })
                        && let Err(e) = self.scene.order_legup_mount(r, base)
                    {
                        eprintln!("{}: {e}", self.scene.sprites[r].label);
                    }
                } else if let Some(h) = game::pick_hero(&self.scene, p, tick) {
                    self.armed = None;
                    self.select_hero(h, add, tick);
                } else {
                    self.armed = None;
                }
                // A plain left click on the ground, an NPC or a scroll keeps the selection (playtest:
                // heroes got deselected after knock-outs and scrolls); X / the UnselectAll key deselects.
            }
            MouseButtonDown { mouse_btn: MouseButton::Right, x, y, .. } => {
                if self.sel.middle_pan {
                    return None;
                }
                // Outside a fight a drag is no sword stroke (0x4e1aa1..0x4e1aa9).
                self.sel.combat_drag = self.sel.heroes.iter().copied().filter(|_| self.armed.is_none()).find(|&h| {
                    self.scene.ai.first_opponent(&self.scene, h).is_some_and(|v| self.scene.can_order(h, Order::Sword, v).is_ok())
                }).map(|hero| CombatDrag { hero, opens: None, points: vec![(x, y)] });
                if self.sel.combat_drag.is_none() && self.armed.is_none() && self.quick_actions.planning().is_none() {
                    self.sel.combat_drag = self.opening_stroke(self.to_map(x, y), tick)
                        .map(|(hero, v)| CombatDrag { hero, opens: Some(v), points: vec![(x, y)] });
                }
                // Right-drag over empty ground with a group lays out a formation line (playtest:
                // left drag box-selects, right drag forms up); otherwise it pans.
                let p = self.to_map(x, y);
                if self.sel.combat_drag.is_none()
                    && self.armed.is_none()
                    && self.sel.heroes.len() >= 2
                    && self.empty_ground(p, tick)
                {
                    self.sel.line_start = Some(p);
                    self.sel.line_drag = Some((x, y, x, y));
                }
                self.sel.pan_from = Some((x, y));
            }
            MouseButtonDown { mouse_btn: MouseButton::Middle, .. } => {
                self.sel.cancel_drag();
                self.sel.middle_pan = true;
            }
            MouseButtonUp { mouse_btn: MouseButton::Middle, .. } => self.sel.middle_pan = false,
            MouseButtonUp { mouse_btn: MouseButton::Right, x, y, .. } => {
                let combat_drag = self.sel.combat_drag.take();
                let line = self.sel.line_start.take().zip(self.sel.line_drag.take());
                self.sel.line_preview = None;
                self.sel.append = self.sel.queue_held;
                if let Some((a, (x0, y0, _, _))) = line
                    && ((x - x0).abs() > 4.0 || (y - y0).abs() > 4.0)
                {
                    self.sel.pan_from = None;
                    if let Some(spots) = formation::line(&self.scene, &self.sel.heroes, a, self.to_map(x, y)) {
                        for (hero, area, target) in spots {
                            self.plan_or_run(QuickCommand::MoveInto { hero, area, target, run: false });
                        }
                    }
                    return None;
                }
                if let Some(mut drag) = combat_drag {
                    if drag
                        .points
                        .last()
                        .is_none_or(|&(lx, ly)| (x - lx).hypot(y - ly) > 0.5)
                    {
                        drag.points.push((x, y));
                    }
                    if drag.opens.is_some() || self.scene.ai.has_opponents(&self.scene, drag.hero) {
                        if self.combat_stroke(&drag.points, drag.opens, tick) {
                            self.sel.pan_from = None;
                            return None;
                        }
                        self.sel.pan_from = Some((x, y));
                    }
                }
                if self.sel.pan_from.take().is_some_and(|(px, py)| (px - x).abs() <= 4.0 && (py - y).abs() <= 4.0) {
                    let who = self.sel.heroes.clone();
                    let p = self.to_map(x, y);
                    let armed = self.armed.take();
                    let carrier = who
                        .iter()
                        .copied()
                        .find(|&h| game::pick_hero(&self.scene, p, tick) == Some(h) && self.scene.actions.heroes.get(&h).is_some_and(|x| x.carrying.is_some()));
                    if let Some(h) = carrier {
                        // Right click on a selected hero who carries a body: put it down.
                        if !self.plan_or_direct(QuickCommand::Drop { hero: h })
                            && let Err(e) = self.scene.order_drop(h)
                        {
                            eprintln!("{}: {e}", self.scene.sprites[h].label);
                        }
                    } else if !who.is_empty() {
                        // A heal is aimed at a hero, possibly the healer herself (anim 238).
                        let heal_target = armed.filter(|&o| o == Order::Heal).and_then(|_| game::pick_hero(&self.scene, p, tick));
                        if let Some(order) = armed.filter(|o| o.on_self() || o.targets_ground()) {
                            self.fire_armed_at(order, p);
                        } else if let (Some(order), Some(v)) = (armed, heal_target.or_else(|| game::pick_npc(&self.scene, p, tick))) {
                            self.fire_armed(order, v);
                        } else if let Some(order) = armed
                            && let Some(ti) = self.scene.aim_target_at(order, p, tick)
                        {
                            self.fire_armed_target(order, ti);
                        } else if armed.is_none()
                            && self.ctrl_held
                            && let Some((h, v)) = game::finish_target(&self.scene, &who, p, tick)
                        {
                            if !self.plan_or_direct(QuickCommand::Action { hero: h, order: Order::Finish, target: v }) {
                                let ok = self.scene.order_action(h, Order::Finish, v).is_ok();
                                self.gameplay_audio.on_hero_order(&self.scene, h, Order::Finish, ok, tick);
                            }
                        } else if armed.is_none()
                            && !add
                            && let Some((h, bonus)) =
                                who.first().and_then(|&h| Some((h, game::net_under(&self.scene, h, p, tick)?)))
                        {
                            // The net over somebody, taken back with him in it (`0x4b14a0`).
                            self.walk_up(QuickCommand::Bonus { hero: h, bonus }, tick);
                        } else if let Some(v) = game::pick_npc(&self.scene, p, tick).or_else(|| {
                            game::pick_hero(&self.scene, p, tick)
                                .filter(|&v| self.scene.hero_down(v) || self.scene.hero_netted(v))
                        }) {
                            // A downed or netted teammate is revived / freed by the first other selected hero.
                            if let Some(&h) = who.iter().find(|&&h| h != v)
                                && !self.plan_or_direct(QuickCommand::Context { hero: h, target: v, modifier: add })
                            {
                                match self.context_order(h, v, add) {
                                    Ok(order) => {
                                        self.gameplay_audio.on_hero_order(&self.scene, h, order, true, tick);
                                    }
                                    Err(e) => {
                                        self.gameplay_audio.on_hero_move(&self.scene, h, false, tick);
                                        eprintln!("{}: {e}", self.scene.sprites[h].label);
                                    }
                                }
                            }
                        } else if let Some(scroll) = self.scene.scroll_at_tick(p, tick) {
                            if !self.walk_up(QuickCommand::Collect { hero: who[0], scroll }, tick) {
                                eprintln!("could not collect scroll at {p:?}");
                            }
                        } else if let Some(bonus) = self.scene.bonus_at_tick(p, tick) {
                            if !self.walk_up(QuickCommand::Bonus { hero: who[0], bonus }, tick) {
                                eprintln!("could not pick up bonus at {p:?}");
                            }
                        } else if let Some(ti) = self.scene.action_target_at(&who, p, tick) {
                            // Mode 3 (`0x4bb240`): only the one selected PC's usable flags make a target; an
                            // arrow-only one or one he cannot use is ground.
                            if !self.walk_up(QuickCommand::Interact { hero: who[0], target: ti }, tick) {
                                eprintln!("could not interact with target {ti} at {p:?}");
                            }
                        } else {
                            let run = self.clicks.click(now_ms, x, y);
                            // `FUN_004debf0` (`0x4dec92..0x4decc6`) -> `FUN_004e9920` [bin]:
                            // with "Go behind house" held, skip the topmost overlapping walk layer.
                            let behind = if self.go_behind_house_held {
                                self.scene.nav.as_ref().and_then(|n| {
                                    let lower = n.locate_below_top(p)?;
                                    (Some(lower) != n.locate(p, None))
                                        .then(|| n.resolve_below_top(p, 32))
                                        .flatten()
                                })
                            } else {
                                None
                            };
                            if let Some((area, target)) = behind {
                                let who = self.plan_each(&who, |hero| QuickCommand::MoveInto { hero, area, target, run })?;
                                if !self.move_group(&who, tick, |scene| scene.order_move_into(&who, area, target, run)) {
                                    eprintln!("no path to {target:?}");
                                }
                            } else {
                                match game::movement_pick(&self.scene, &who, p) {
                                    game::MovePick::Landing((area, landing, _)) => {
                                        let who = self.plan_each(&who, |hero| QuickCommand::MoveInto { hero, area, target: landing, run })?;
                                        if !self.move_group(&who, tick, |scene| scene.order_move_into(&who, area, landing, run)) {
                                            eprintln!("no path to {landing:?}");
                                        }
                                    }
                                    game::MovePick::Patch(k) => {
                                        if let Some((area, target)) = self.scene.patch_goal(k) {
                                            let who = self.plan_each(&who, |hero| QuickCommand::MoveInto { hero, area, target, run })?;
                                            if !self.move_group(&who, tick, |scene| scene.order_move_into(&who, area, target, run)) {
                                                eprintln!("no path to {target:?}");
                                            }
                                        } else {
                                            self.scene.no_room.extend(who.first());
                                        }
                                    }
                                    game::MovePick::Door(link) => {
                                        let who = self.plan_each(&who, |hero| QuickCommand::Door { hero, link, run })?;
                                        if !self.move_group(&who, tick, |scene| scene.order_through_door(&who, link, run)) {
                                            eprintln!("door {link}: locked or no path");
                                        }
                                    }
                                    game::MovePick::Ground => {
                                        let who = self.plan_each(&who, |hero| QuickCommand::Move { hero, target: p, run })?;
                                        if !self.move_group(&who, tick, |scene| scene.order_move(&who, p, run)) {
                                            eprintln!("no path to {p:?}");
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            MouseMotion { x, y, .. } if self.sel.line_drag.is_some() => {
                if let Some(d) = self.sel.line_drag.as_mut() {
                    (d.2, d.3) = (x, y);
                }
            }
            MouseMotion { x, y, .. } if self.sel.combat_drag.is_some() => {
                if let Some(drag) = self.sel.combat_drag.as_mut() {
                    let last = *drag.points.last().unwrap_or(&(x, y));
                    if (x - last.0).hypot(y - last.1) >= 3.0 && drag.points.len() < 64 {
                        drag.points.push((x, y));
                    }
                    let start = drag.points[0];
                    if (x - start.0).hypot(y - start.1) > 14.0 {
                        self.sel.pan_from = None;
                    }
                }
            }
            // The press decides, not the buttons the motion reports: SDL counts those per device.
            MouseMotion { xrel, yrel, .. } if self.sel.pan_from.is_some() || self.sel.middle_pan => {
                self.cam.x -= xrel / self.cam.zoom;
                self.cam.y -= yrel / self.cam.zoom;
                if let Some(p) = self.sel.pan_from.as_mut() {
                    p.0 = f32::INFINITY;
                }
            }
            MouseWheel { y, mouse_x, mouse_y, .. } if y != 0.0 => {
                self.zoom_by(view, Some((mouse_x, mouse_y)), if y > 0.0 { ZOOM_STEP } else { 1.0 / ZOOM_STEP })
            }
            _ => {}
        }
        None
    }

    /// Right-click context action of `h` on `v`: an NPC holding a scroll (`AttachScrollToNPC`) hands
    /// it over (`FUN_0048be40` `+0x500` branch, element `0xaf`) and a beggar is paid, or refuses
    /// when the purse holds under 50 (`FUN_00470e50`), before any other context order
    /// (`Scene::order_beggar_or_scroll`). Reported as `Order::Pickpocket`, like the other walk-up
    /// interactions.
    fn context_order(&mut self, h: usize, v: usize, modifier: bool) -> Result<Order, &'static str> {
        if let Some(r) = self.scene.order_beggar_or_scroll(h, v, modifier) {
            return r.map(|()| Order::Pickpocket);
        }
        self.scene.order_context(h, v, modifier)
    }

    /// Planning captures the click first. V + right click appends to playback [eng].
    /// Only a direct order replaces playback and stops the hero’s scripted work; on a protected scripted walk
    /// it waits for the arrival. Returns the heroes to order now, `None` when there are none.
    fn plan_each(&mut self, who: &[usize], command: impl Fn(usize) -> QuickCommand) -> Option<Vec<usize>> {
        if self.quick_actions.planning().is_some() && !who.is_empty() {
            for &h in who {
                self.quick_actions.plan(command(h));
            }
            return None;
        }
        if self.sel.append {
            for &h in who {
                self.quick_actions.append(command(h));
            }
            return None;
        }
        let mut now = Vec::new();
        for &h in who {
            self.quick_actions.abort(h);
            if self.script.as_ref().is_some_and(|rt| rt.walk_protected(h)) {
                self.quick_actions.append(command(h));
                continue;
            }
            // ... and whatever a script sequence had him do (the Sherwood work routines).
            if let Some(rt) = self.script.as_mut() {
                rt.player_ordered(h);
            }
            now.push(h);
        }
        (!now.is_empty() || who.is_empty()).then_some(now)
    }

    fn plan_or_direct(&mut self, command: QuickCommand) -> bool {
        let hero = command.hero();
        self.plan_each(&[hero], |_| command.clone()).is_none()
    }

    /// Plans `command`, or carries it out now: `None` when planned, else whether it worked.
    fn plan_or_run(&mut self, command: QuickCommand) -> Option<bool> {
        (!self.plan_or_direct(command.clone())).then(|| self.run_quick_command(&command))
    }

    /// A walk-up order (pickup, interaction) with the hero's move bark; `false` only when it failed.
    fn walk_up(&mut self, command: QuickCommand, tick: u64) -> bool {
        let ok = self.plan_or_run(command.clone());
        if let Some(ok) = ok {
            self.gameplay_audio.on_hero_move(&self.scene, command.hero(), ok, tick);
        }
        ok != Some(false)
    }

    /// Sequence elements other than moves (0x14/15) require no melee opponents (+0x268,
    /// 0x490664..0x490688). Crouch/get up use the separate simple-action path (0x4908b9/c2).
    /// A stored drop (0x66) requires a carried body (+0x5cc, 0x49c81a) [bin].
    fn quick_command_valid(&self, c: &QuickCommand) -> bool {
        let sc = &self.scene;
        let hero = c.hero();
        if hero >= sc.sprites.len() || sc.hero_down(hero) || sc.is_down(hero) || !sc.hero_in_play(hero) {
            return false;
        }
        let visible = |i: usize| i < sc.sprites.len() && !sc.sprites[i].hidden;
        match *c {
            QuickCommand::Move { .. }
            | QuickCommand::MoveInto { .. }
            | QuickCommand::Door { .. }
            | QuickCommand::Crouch { .. } => true,
            _ if sc.ai.has_opponents(sc, hero) => false,
            QuickCommand::Drop { .. } => sc.actions.heroes.get(&hero).is_some_and(|x| x.carrying.is_some()),
            QuickCommand::Action { order, target, .. } => visible(target) && sc.can_order(hero, order, target).is_ok(),
            QuickCommand::Context { target, modifier, .. } => visible(target) && self.context_valid(hero, target, modifier),
            QuickCommand::Collect { scroll, .. } => sc.world.scrolls.scrolls.get(scroll).is_some_and(|sc| !sc.collected),
            QuickCommand::ActionAt { order, .. } => {
                let target = if order.targets_ground() { usize::MAX } else { hero };
                (order != Order::ThrowPurse || self.can_afford_purse()) && sc.can_order(hero, order, target).is_ok()
            }
            QuickCommand::ShootTarget { order, target, .. } => {
                let flag = Scene::aim_flag(order).unwrap_or(0);
                let item = order.item().unwrap_or(rhviewer::actions::ITEM_BOW);
                sc.world.targets.targets.get(target).is_some_and(|t| t.active && t.flags & flag != 0 && t.sprite.is_some_and(visible))
                    && sc.actions.heroes.get(&hero).is_some_and(|x| x.item_count(item) > 0)
            }
            QuickCommand::Bonus { bonus, .. } => {
                sc.world.bonuses.bonuses.get(bonus).is_some_and(|b| !b.collected) && sc.can_collect_bonus(hero, bonus)
            }
            QuickCommand::Interact { target, .. } => {
                sc.world.targets.targets.get(target).is_some_and(|t| t.active) && sc.target_interact_kind(hero, target).is_some()
            }
            QuickCommand::Protect { target, .. } => {
                visible(target) && sc.actions.heroes.contains_key(&target) && !sc.hero_down(target)
                    && sc.can_order(hero, Order::Shield, target).is_ok()
            }
            QuickCommand::Mount { base, .. } => {
                sc.actions.heroes.contains_key(&base) && !sc.hero_down(base) && !sc.hero_netted(base)
            }
        }
    }

    /// Dry run of [`Self::context_order`]: whether the right-click action of `h` on `v` can be done.
    fn context_valid(&self, h: usize, v: usize, modifier: bool) -> bool {
        let sc = &self.scene;
        if sc.actions.heroes.contains_key(&v) {
            return (sc.hero_down(v) || sc.hero_netted(v)) && sc.can_order(h, Order::Revive, v).is_ok();
        }
        if sc.npc_scroll_for(h, v).is_some() || (!modifier && sc.beggar_for(h, v)) {
            return true;
        }
        sc.npc_context_order(h, v, modifier).is_ok_and(|o| sc.can_order(h, o, v).is_ok())
    }

    /// Msg 1: launch slot `slot` of hero `h`, or of every hero (horn, key).
    fn launch_quick_actions(&mut self, h: Option<usize>, slot: usize) {
        let mut quick = std::mem::take(&mut self.quick_actions);
        let ok = match h {
            Some(h) => quick.launch(h, slot, |c| self.quick_command_valid(c)) as usize,
            None => quick.launch_all(slot, |c| self.quick_command_valid(c)),
        };
        self.quick_actions = quick;
        if ok == 0 {
            // Msg 2: the QuickAction cannot be carried out (or there is none); the slot is kept.
            eprintln!("QuickAction {} cannot be launched", slot + 1);
            self.jingles.push(jingle::NO_QUICK_ACTION);
        }
    }

    fn step_quick_action(&mut self) {
        let script = self.script.as_ref();
        for command in self.quick_actions.next(&self.scene, |h| script.is_some_and(|rt| rt.walk_protected(h))) {
            let hero = command.hero();
            if let Some(rt) = self.script.as_mut() {
                rt.player_ordered(hero);
            }
            let ok = self.run_quick_command(&command);
            if !ok {
                eprintln!("QuickAction of {} stopped: {command:?} failed", self.scene.sprites[hero].label);
                self.quick_actions.abort(hero);
            }
        }
    }

    /// Drop or lower a raised shield only after a player walk/pickup/door order succeeded
    /// (automatic escort walks keep the shield up, failed orders leave it raised).
    fn clear_shield_after_order(&mut self, h: usize) {
        if !self.scene.shield_raised(h) {
            return;
        }
        if self.scene.sprites[h].motion.as_deref().is_some_and(|m| m.is_moving()) {
            self.scene.drop_shield(h);
        } else {
            self.scene.lower_shield(h);
        }
    }

    fn move_group(&mut self, who: &[usize], tick: u64, order: impl FnOnce(&mut Scene) -> usize) -> bool {
        // Group orders can move only part of the selection. Compare paths before dropping shields.
        let path = |scene: &Scene, h: usize| {
            scene.sprites[h].motion.as_deref().map(|m| (m.path.len(), m.path.last().map(|p| (p.area, p.pos))))
        };
        let before: Vec<_> = who.iter().copied()
            .filter(|&h| self.scene.shield_raised(h))
            .map(|h| (h, path(&self.scene, h).unwrap_or((0, None))))
            .collect();
        self.scene.no_room.clear();
        let moved = order(&mut self.scene) > 0;
        // Remark 0xe of each hero whose spot has no room (`0x4cb276`) [bin].
        for h in std::mem::take(&mut self.scene.no_room) {
            if moved || who.first() != Some(&h) {
                self.gameplay_audio.on_hero_move(&self.scene, h, false, tick);
            }
        }
        if moved {
            for (h, old) in before {
                let Some(m) = self.scene.sprites[h].motion.as_deref() else { continue };
                if who.len() == 1 || (m.is_moving() && (old.0 == 0 || path(&self.scene, h) != Some(old))) {
                    self.scene.drop_shield(h);
                }
            }
        }
        if let Some(&h) = who.first() {
            self.gameplay_audio.on_hero_move(&self.scene, h, moved, tick);
        }
        moved
    }

    fn hero_at_area_target(&self, hero: usize, area: usize, target: (f32, f32)) -> bool {
        if self.scene.hero_down(hero) || self.scene.hero_netted(hero) {
            return false;
        }
        self.scene.sprites[hero].motion.as_deref().is_some_and(|m| {
            m.area == Some(area) && (m.pos.0 - target.0).hypot(m.pos.1 - target.1) <= 4.0
        })
    }

    fn hero_at_move_target(&self, hero: usize, target: (f32, f32)) -> bool {
        let Some((ta, tp)) = self.scene.nav.as_ref().and_then(|n| n.resolve(target, None, 32)) else {
            return false;
        };
        self.hero_at_area_target(hero, ta, tp)
    }

    fn run_quick_command(&mut self, command: &QuickCommand) -> bool {
        use QuickCommand::*;

        match *command {
            Move { hero, target, run } => {
                if self.scene.order_move(&[hero], target, run) > 0 {
                    self.scene.drop_shield(hero);
                    true
                } else {
                    self.hero_at_move_target(hero, target)
                }
            }
            Action { hero, order, target } => self.scene.order_action(hero, order, target).is_ok(),
            Context { hero, target, modifier } => self.context_order(hero, target, modifier).is_ok(),
            Collect { hero, scroll } => {
                let ok = self.scene.order_collect_scroll(hero, scroll);
                if ok {
                    self.clear_shield_after_order(hero);
                }
                ok
            }
            ActionAt { hero, order, at } => {
                if order == Order::ThrowPurse && !self.can_afford_purse() {
                    return false;
                }
                if order.targets_ground() {
                    self.scene.order_at(hero, order, at).is_ok()
                } else {
                    self.scene.order_action(hero, order, hero).is_ok()
                }
            }
            ShootTarget { hero, order, target } => self
                .scene
                .world
                .targets
                .targets
                .get(target)
                .and_then(|t| t.sprite)
                .is_some_and(|si| self.scene.order_aim_target(hero, order, si).is_ok()),
            Bonus { hero, bonus } => {
                let ok = self.scene.order_collect_bonus(hero, bonus);
                if ok {
                    self.clear_shield_after_order(hero);
                }
                ok
            }
            Drop { hero } => self.scene.order_drop(hero).is_ok(),
            Crouch { hero, crouch } => self.scene.order_crouch(hero, crouch).is_ok(),
            MoveInto { hero, area, target, run } => {
                if self.scene.order_move_into(&[hero], area, target, run) > 0 {
                    self.scene.drop_shield(hero);
                    true
                } else {
                    self.hero_at_area_target(hero, area, target)
                }
            }
            Door { hero, link, run } => {
                let ok = self.scene.order_through_door(&[hero], link, run) > 0;
                if ok {
                    self.scene.drop_shield(hero);
                }
                ok
            }
            Interact { hero, target } => match self.scene.target_interact_kind(hero, target) {
                Some(kind) => {
                    let ok = self.scene.order_interact_target(hero, target, kind);
                    if ok {
                        self.clear_shield_after_order(hero);
                    }
                    ok
                }
                None => false,
            },
            Protect { hero, target, at } => {
                self.scene.hero_in_play(target) && self.scene.order_shield(hero, Some(at), (target != hero).then_some(target)).is_ok()
            }
            Mount { hero, base } => self.scene.order_legup_mount(hero, base).is_ok(),
        }
    }

    /// Marks what the mouse means on the map. Its place in the window and on the map, and whether nothing covers that.
    fn point_out(&mut self, hud: bool) -> ((f32, f32), (f32, f32), bool) {
        let tick = self.tick();
        let (x, y) = self.hud.mouse_pos;
        let (mx, my) = (x * self.ui_scale, y * self.ui_scale);
        let at = self.to_map(mx, my);
        let on_map = !self.popup_open() && !self.hud.hits_ui(x, y);
        let hover = (hud && on_map).then(|| rhviewer::highlight::hovered(&self.scene, self.hud.cursor, at, tick)).flatten();
        self.renderer.highlights.hover = hover.or_else(|| self.scene.lucky_captor(self.hud.captor_button().filter(|_| hud)?));
        self.renderer.highlights.pointed = if !hud || self.popup_open() || self.input_locked() {
            Pointed::Nothing
        } else if self.go_behind_house_held {
            Pointed::Everything
        } else if on_map && self.armed.is_none_or(|o| self.sel.heroes.first().is_some_and(|&h| self.scene.item_stance(h) == Some(o))) {
            rhviewer::highlight::pointed(&self.scene, &self.sel.heroes, self.hud.cursor, at)
        } else {
            Pointed::Nothing
        };
        let up = hud && on_map && self.hud.cursor == rhviewer::ui::CursorKind::JumpUp;
        self.renderer.highlights.boost = up.then(|| self.scene.boost_spot(&self.sel.heroes, at)).flatten();
        self.renderer.highlights.select(&self.sel.heroes, tick);
        ((mx, my), at, on_map)
    }

    fn draw<T: RenderTarget<Context = C>>(&mut self, ui: &mut Ui<'_, 'tc, T>, dbg: &Debug, hud: bool, ui_tick: u64) -> Result<()> {
        let tick = self.tick();
        let view = ui.canvas.output_size()?;
        self.cam.clamp((self.scene.backdrop.width, self.scene.backdrop.height), view);
        let ((mx, my), at, on_map) = self.point_out(hud);
        self.renderer.scenery_fraction = (self.time / TICK_SECONDS).fract() as f32;
        profile::time(Stage::Scene, || -> Result<()> {
            for _ in 0..profile::scene_repeat() {
                rhviewer::render::draw_scene(&mut self.renderer, ui, &self.scene, self.script.as_ref(), &self.cam, tick, dbg.opts)?;
            }
            Ok(())
        })?;
        let backdrop = &self.scene.backdrop;
        let map = rhviewer::render::map_clip((backdrop.width, backdrop.height), &self.cam, view);
        ui.canvas.set_clip_rect(map);
        if hud {
            rhviewer::render::draw_informer_marks_with_options(
                ui.canvas, &self.scene, &self.cam, tick, self.color_palette, self.reduced_flashes,
            )?;
            self.hud.draw_quick_markers(ui, &self.scene, &self.quick_actions, &self.sel.heroes, &self.cam, ui_tick)?;
        }
        if self.hud.show_walk_overlay {
            rhviewer::render::draw_accessible_overlay_with_palette(
                ui.canvas, &self.scene, &self.cam, &self.sel.heroes, self.color_palette,
            )?;
        }
        ui.canvas.set_clip_rect(None);
        let line = self.sel.line_start.filter(|_| self.armed.is_none());
        let line_draw = if let (Some(a), Some((x0, y0, x1, y1))) = (line, self.sel.line_drag)
            && ((x1 - x0).abs() > 4.0 || (y1 - y0).abs() > 4.0)
        {
            let b = (self.cam.x + x1 / self.cam.zoom, self.cam.y + y1 / self.cam.zoom);
            let feet: Vec<(f32, f32)> = self.sel.heroes.iter().map(|&h| self.scene.feet_of(h)).collect();
            let key: LineKey = (self.sel.heroes.clone(), feet, a, (b.0.round() as i32, b.1.round() as i32), tick / 25);
            if self.sel.line_preview.as_ref().is_none_or(|(k, _)| *k != key) {
                let spots = formation::line(&self.scene, &self.sel.heroes, a, b);
                self.sel.line_preview = Some((key, spots));
            }
            Some((a, b, self.sel.line_preview.as_ref().and_then(|(_, s)| s.as_deref())))
        } else {
            self.sel.line_preview = None;
            None
        };
        draw_orders(ui.canvas, &self.scene, &self.cam, &self.sel, dbg.opts.overlay, dbg.graph, &[], line_draw, self.color_palette)?;
        if self.hud.show_enemy_fov || self.fov_held {
            ui.canvas.set_clip_rect(map);
            rhviewer::ai::overlay::draw_with_palette(
                ui.canvas, &self.scene, &self.scene.ai, &self.cam, self.alpha_fov, false, self.color_palette,
            )?;
            ui.canvas.set_clip_rect(None);
        }
        if hud {
            if self.cam.zoom < rhviewer::scene::PICK_EXACT_ZOOM && on_map {
                self.scene.set_pick_zoom(self.cam.zoom);
                let picked = game::pick_character(&self.scene, at, tick);
                draw_hover_ring(ui.canvas, &self.scene, &self.cam, picked, self.color_palette)?;
            }
            // Sherwood: outline and name the workplace under the pointer [eng].
            if let Some(rt) = self.script.as_ref().filter(|rt| rt.host.hq.in_hq && on_map) {
                rhviewer::ui::workplaces::draw_workplace_hover(ui, &self.cam, &self.scene, rt, at, (mx, my))?;
            }
            // The arc of the throw being aimed (`0x4d12d7`, in range only) [bin].
            if let rhviewer::ui::CursorKind::Item(order, true) = self.hud.cursor
                && self.armed == Some(order)
                && self.quick_actions.planning().is_none()
                && !self.popup_open()
                && let Some(h) = self.scene.armed_hero(&self.sel.heroes, order)
            {
                let target = match order {
                    Order::ThrowApple | Order::Catapult => {
                        let boom = self.scene.aim_target_at(order, at, tick);
                        boom.and_then(|t| self.scene.world.targets.targets[t].sprite)
                            .or_else(|| game::pick_character(&self.scene, at, tick))
                    }
                    _ => None,
                };
                let aimed = target.is_some() || !matches!(order, Order::ThrowApple | Order::Catapult);
                if let Some(arc) = aimed.then(|| self.scene.throw_preview(h, order, target, at)).flatten() {
                    draw_throw_arc(ui.canvas, &self.cam, &arc, self.color_palette)?;
                }
            }
            // Armed bow over a character out of range: show the walk-up before the shot [eng].
            // Not while planning QuickActions (the hero starts from the end of earlier steps).
            if self.hud.cursor == rhviewer::ui::CursorKind::TargetWalk
                && self.quick_actions.planning().is_none()
                && !self.popup_open()
                && let Some((h, v)) = game::shoot_walk_pair(&self.scene, &self.sel.heroes, self.armed, at, tick)
            {
                // Search again only when one of them moves, and every second for doors and bridges.
                let key = (h, v, self.scene.feet_of(h), self.scene.feet_of(v), tick / 25);
                if self.sel.walk_stop.is_none_or(|(k, _)| k != key) {
                    self.sel.walk_stop = Some((key, self.scene.shoot_walk_stop(h, v)));
                }
                if let Some((_, Some(stop))) = self.sel.walk_stop {
                    draw_shoot_walk_preview(ui.canvas, &self.scene, &self.cam, (h, v, stop), self.color_palette)?;
                }
            }
            draw_offscreen_hero_arrows(ui.canvas, &self.scene, &self.cam, &self.sel.heroes, view, HUD_TRAY_H * self.ui_scale, self.color_palette)?;
            profile::time(Stage::Ui, || ui.scaled(self.ui_scale, |ui| self.draw_ui(ui, ui_tick)))?;
        }
        // #262 ScreenEffect: fade to black and back over `n` frames (Game.exe 0x57bff0).
        if let Some((t0, n)) = self.script.as_ref().and_then(|rt| rt.host.screen_effect)
            && n > 0
        {
            let k = tick.saturating_sub(t0) as f32 / n as f32;
            if k < 1.0 {
                let peak = if self.reduced_flashes { 110.0 } else { 255.0 };
                let a = (1.0 - (2.0 * k - 1.0).abs()) * peak;
                ui.dim(a as u8)?;
            }
        }
        Ok(())
    }

    fn draw_ui<T: RenderTarget<Context = C>>(&mut self, ui: &mut Ui<'_, 'tc, T>, ui_tick: u64) -> Result<()> {
        // Message scrolls go over the HUD, so the minimap and the objectives panel do not cover their
        // text on a small window; only the pointer stays above them.
        let scripted = self.script.as_ref().and_then(|rt| rt.popup());
        let scroll = self.victory_prompt_open() || scripted.is_some() || !self.dialog_popups.is_empty();
        let pointer = self.hud.draw_cursor;
        let (w, h) = ui.view();
        self.hud.set_view_size(w as u32, h as u32);
        self.hud.draw_cursor = pointer && !scroll;
        let drawn = self.hud.draw(ui, &self.cam, ui_tick);
        self.hud.draw_cursor = pointer;
        drawn?;
        // Script popups belong to the running mission (not under the briefing / result screens).
        let boxed = if self.victory_prompt_open() {
            let text_override = Some(leave_prompt::question(ui.sys));
            Some((Popup { text_override, ..Popup::default() }, &leave_prompt::LABELS))
        } else if let Some(id) = scripted {
            ui.popup(&script_popup(id), 0)?;
            None
        } else {
            let portrait_frame = self.dialog_mouth.0.frame;
            self.dialog_popups.front().map(|p| (Popup { portrait_frame, ..p.clone() }, &dialogue_menu::LABELS))
        };
        if let Some((popup, labels)) = boxed {
            self.dialog_box = ui.popup(&popup, dialogue_menu::BUTTON_ROW_RESERVE)?;
            if let Some(b) = self.dialog_box {
                let hover = dialogue_menu::hit(b, self.dialog_mouse.0, self.dialog_mouse.1);
                dialogue_menu::draw(ui, b, labels, hover, self.dialog_press == hover)?;
            }
        }
        if pointer && scroll {
            self.hud.draw_pointer(ui, ui_tick)?;
        }
        Ok(())
    }
}

fn debug_key(k: Keycode, shift: bool) -> bool {
    matches!(k, Keycode::F1 | Keycode::L | Keycode::O | Keycode::M | Keycode::N | Keycode::F7 | Keycode::F8)
        || (k == Keycode::G && shift)
}

fn apply_settings(s: &MenuSettings, audio: Option<&mut Audio>, opts: &mut DrawOptions) {
    opts.transparent_shadows = s.transparent_shadows;
    opts.alpha_fov = s.alpha_fov;
    opts.color_palette = s.color_palette;
    if let Some(a) = audio {
        a.set_sfx_volume(s.fx_volume);
        a.set_music_volume(s.music_volume);
        a.set_dialogue_volume(s.dialogue_volume);
        a.set_comments_volume(s.comments_volume);
        a.set_comments_frequency(s.comments_frequency);
    }
}

fn difficulty_to_level(d: rhviewer::ui::Difficulty) -> u8 {
    match d {
        rhviewer::ui::Difficulty::Easy => 0,
        rhviewer::ui::Difficulty::Medium => 1,
        rhviewer::ui::Difficulty::Hard => 2,
    }
}

fn level_to_difficulty(level: u8) -> rhviewer::ui::Difficulty {
    match level {
        0 => rhviewer::ui::Difficulty::Easy,
        2 => rhviewer::ui::Difficulty::Hard,
        _ => rhviewer::ui::Difficulty::Medium,
    }
}

/// Sync the Options menu difficulty into an unstarted campaign only: once a campaign is active or
/// has progress, its difficulty stays fixed as in the original (`0x438710`).
fn sync_difficulty(flow: &mut GameFlow, difficulty: rhviewer::ui::Difficulty) {
    if !flow.in_campaign
        && let Some(c) = flow.campaign.as_mut().filter(|c| !c.has_progress())
    {
        c.difficulty = difficulty_to_level(difficulty);
    }
}

/// Reload settings, campaign progress, save slots, and live audio/graphics options after switching
/// or creating an active player profile (`RHPlayerProfileManager` `0x55e410`).
fn reload_active_profile(
    gd: &Gd,
    seed: Option<u32>,
    profile_store: &mut ProfileStore,
    menu: &mut Menu,
    flow: &mut GameFlow,
    dbg: &mut Debug,
    mut audio: Option<&mut Audio>,
) {
    let settings = load_settings();
    menu.set_settings(settings);
    apply_settings(&settings, audio.as_deref_mut(), &mut dbg.opts);
    flow.replace_campaign(load_campaign(gd, seed));
    if let Some(p) = profile_store.active() {
        flow.seed_campaign_totals(p.score, p.duration_secs);
    }
    sync_difficulty(flow, settings.difficulty);
    menu.refresh_save_slots();
    sync_profiles(profile_store, menu, flow, true);
}

/// Copies the campaign totals into the active profile (saved if `save`) and shows the profiles in the menu.
fn sync_profiles(profile_store: &mut ProfileStore, menu: &mut Menu, flow: &GameFlow, save: bool) {
    if let Some(c) = flow.campaign.as_ref() {
        let (sc, sp, dur) = flow.campaign_profile_stats();
        profile_store.update_active_from_campaign(c, sc, sp, dur);
        if save {
            let _ = profile_store.save();
        }
    }
    menu.set_campaign(flow.campaign.as_ref());
    menu.set_profiles(profile_store.profiles.clone(), profile_store.active_id);
}

fn warn<T>(what: &str, r: Result<T>) -> Option<T> {
    r.map_err(|e| eprintln!("warning: {what}: {e:#}")).ok()
}

/// Briefing title of `mission` for the loading screen.
fn mission_title(sys: &TextSystem, mission: &str) -> Option<String> {
    game::briefing_text(sys, mission).map(|(t, _, _)| t).filter(|t| !t.is_empty())
}

fn start_level_audio(a: &mut Audio, scene: &Scene, mission_ambient: Option<&str>) {
    resume_level_audio(a, scene, mission_ambient, None, 0.0);
}

fn resume_level_audio(
    a: &mut Audio,
    scene: &Scene,
    mission_ambient: Option<&str>,
    saved_track: Option<&str>,
    saved_secs: f64,
) {
    a.forget_paused();
    let run = |a: &mut Audio| -> Result<()> {
        if let Some(raw) = scene.level.raw_chunk("LOUD") {
            let loud = rhviewer::formats::loud::parse_loud_chunk(raw)?;
            a.set_level_sources_for_mode(&loud, scene.mission.mode);
        }
        if let Some(track) = saved_track
            .or(mission_ambient)
            .or_else(|| rhviewer::audio::level_music_name(&scene.mission.level, scene.mission.mode))
        {
            a.resume_music(track, (saved_secs > 0.0).then_some(saved_secs))?;
        }
        Ok(())
    };
    warn("level audio", run(a));
}

fn stop_level_audio(a: &mut Audio) {
    a.forget_paused();
    a.set_level_sources(&[]);
    a.stop_music(0.5);
}

fn run_game(args: &Args, gd: &Gd, bank: &SpriteBank) -> Result<()> {
    let sdl = sdl3::init()?;
    if let Some(d) = args.render_driver.as_deref() {
        sdl3::hint::set("SDL_RENDER_DRIVER", d);
    }
    let video = sdl.video()?;
    let mut wb = video.window("Robin Hood: The Legend of Sherwood", args.size.0, args.size.1);
    // A fixed-size benchmark window (tiling compositors float it, keeping its size).
    if !args.bench {
        wb.resizable();
    }
    let mut window = wb.position_centered().build()?;
    // The HUD is laid out for the original's 800x600 minimum; narrower windows would let the
    // top-left and top-right controls collide.
    if let Err(e) = window.set_minimum_size(800, 600) {
        eprintln!("warning: window minimum size: {e}");
    }
    let mut canvas = window.into_canvas();
    let vsync = args.vsync.unwrap_or(!args.bench);
    // SAFETY: plain FFI call on a live renderer.
    unsafe { sdl3::sys::render::SDL_SetRenderVSync(canvas.raw(), vsync as i32) };
    if args.profile || args.bench || profile::requested_by_env() {
        let (w, h) = canvas.output_size()?;
        let mission = args.mission.as_deref().map(|m| format!(" mission={m}")).unwrap_or_default();
        profile::enable(format!("driver={} vsync={} size={w}x{h}{mission}", canvas.renderer_name, vsync as u8), true);
    }
    // `--bench`: frames drawn since the mission started playing.
    let mut bench_frame: Option<u32> = None;
    sdl.mouse().show_cursor(false);
    let creator = canvas.texture_creator();
    let mut sys = TextSystem::load(gd).context("text system (fonts, DEFAULT.RES, Level.res)")?;
    let mut tex = UiTextures::new(&creator);
    let mut profile_store = ProfileStore::load_or_init();
    let mut menu = Menu::new(gd, &sys)?;
    // The benchmark ignores the player's saved options (same frames on every machine).
    let mut initial = if args.bench { MenuSettings::default() } else { load_settings() };
    if args.colorblind {
        initial.color_palette = ColorPalette::ColorBlind;
    }
    menu.set_settings(initial);
    tex.color_palette = menu.settings.color_palette;
    tex.set_hd(menu.settings.hd_backgrounds, None);
    tex.reduced_flashes = menu.settings.reduced_flashes;
    sys.set_remade(menu.settings.remade_art);
    let bindings_set = KeyBindingSet::load(gd);
    let mut audio = warn("audio disabled", Audio::with_sdl(&sdl, gd));
    let mut dbg = Debug { keys: args.debug, opts: DrawOptions { overlay: args.overlay, ..Default::default() }, graph: args.graph, frozen: false };
    apply_settings(&menu.settings, audio.as_mut(), &mut dbg.opts);
    let mut flow = GameFlow::new(load_campaign(gd, args.seed));
    if let Some(p) = profile_store.active() {
        flow.seed_campaign_totals(p.score, p.duration_secs);
    }
    sync_difficulty(&mut flow, menu.settings.difficulty);
    flow.cinematics = !args.no_cinematics;
    sync_profiles(&mut profile_store, &mut menu, &flow, false);
    let mut cinematic: Option<rhviewer::video::Cinematic> = None;
    let mut video_cache = rhviewer::video::VideoTexture::new(&creator);
    let loading_screen = warn("loading screen disabled", LoadingScreen::load(gd));
    let mut session: Option<Session<_>> = None;
    let mut pending = Vec::new();
    let mut toast: Option<(String, Instant)> = None;
    if let Some(m) = args.mission.as_deref() {
        let in_campaign = flow.campaign.as_ref().is_some_and(|c| c.next().is_some_and(|n| n.file.eq_ignore_ascii_case(m)));
        pending.push(flow.start_mission(m, in_campaign));
    } else {
        // The intro plays before the main menu (WinMain 0x40b0b0).
        pending.push(flow.startup());
    }
    let mut events = sdl.event_pump()?;
    let keyboard = sdl.keyboard();
    let start = Instant::now();
    let mut last = Instant::now();
    let mut mouse = (0.0f32, 0.0f32);
    let mut briefing_buttons = Vec::new();
    let mut outcome_buttons = Vec::new();
    let mut report_buttons = Vec::new();
    let mut map_hits: Vec<campaign_map::Hit<MapHit>> = Vec::new();
    let mut team_hits: Vec<campaign_map::Hit<TeamHit>> = Vec::new();
    // Hot-plugged pads (`GamepadAdded` / `GamepadRemoved`); without one nothing changes [eng].
    let mut pads = Gamepads::new(&sdl, menu.settings.gamepad, menu.settings.gamepad_cursor_speed);
    if let Ok((w, h)) = canvas.output_size() {
        pads.mapper.mouse_moved(w as f32 / 2.0, h as f32 / 2.0);
    }
    let mut pad_carry: Vec<PadOutput> = Vec::new();
    let mut pad_clock = Instant::now();
    'main: loop {
        let t_events = profile::start();
        let view = canvas.output_size()?;
        // UI size [eng]: menus and screens are laid out in `view / ui_s` logical pixels.
        let ui_s = menu.settings.ui_scale.factor(view);
        let ui_view = (((view.0 as f32 / ui_s).round() as u32).max(1), ((view.1 as f32 / ui_s).round() as u32).max(1));
        menu.set_view_size(ui_view.0, ui_view.1);
        if let Some(s) = session.as_mut() {
            s.ui_scale = ui_s;
            s.hud.ui_scale = ui_s;
        }
        let ui_tick = (start.elapsed().as_secs_f64() / TICK_SECONDS) as u64;
        let active_bindings = bindings_set.resolve(&menu.settings);
        // The gamepad [eng]: its events become the mouse / keyboard events (and session commands)
        // they stand for, in order; the left stick moves the cursor once a frame after them.
        let s = &menu.settings;
        if (pads.mapper.enabled, pads.mapper.cursor_speed) != (s.gamepad, s.gamepad_cursor_speed) {
            pad_carry.extend(pads.mapper.configure(s.gamepad, s.gamepad_cursor_speed));
        }
        let pad_ctx = if flow.state == State::Playing { PadContext::Playing } else { PadContext::Menu };
        let mut inputs = std::mem::take(&mut pad_carry);
        for ev in events.poll_iter() {
            if let Some(out) = pads.handle(&ev, pad_ctx) {
                inputs.extend(out);
                continue;
            }
            if let Event::MouseMotion { x, y, .. } = ev {
                pads.mapper.mouse_moved(x, y);
            }
            inputs.push(PadOutput::Event { ev, mods: Mod::NOMOD });
        }
        let pad_dt = pad_clock.elapsed().as_secs_f32().min(0.1);
        pad_clock = Instant::now();
        inputs.extend(pads.mapper.update(pad_dt, view, pad_ctx));
        for input in inputs {
            let (ev, pad_mods) = match input {
                PadOutput::Event { ev, mods } => (ev, mods),
                PadOutput::Command(cmd) => {
                    if flow.state == State::Playing
                        && !args.bench
                        && let Some(s) = session.as_mut()
                        && let Some(a) = s.pad_command(cmd)
                    {
                        pending.push(flow.on_ui(&a));
                    }
                    continue;
                }
            };
            // The benchmark plays itself (only closing the window stops it).
            if args.bench && !matches!(ev, Event::Quit { .. }) {
                continue;
            }
            if let Event::MouseMotion { x, y, .. } = ev {
                mouse = (x, y);
            }
            match ev {
                Event::Quit { .. } => break 'main,
                Event::KeyDown { keycode: Some(Keycode::F12), repeat: false, .. }
                    if !session.as_ref().is_some_and(|s| s.popup_open())
                        && !(matches!(flow.state, State::Menu | State::Paused) && menu.is_capturing_input()) =>
                {
                    dbg.keys = !dbg.keys;
                    eprintln!("debug keys {}", if dbg.keys { "on" } else { "off" });
                    continue;
                }
                _ => {}
            }
            // Screens other than the mission see pointer coordinates in the scaled UI's pixels
            // (the mission splits HUD and map itself, `Session::handle_event`).
            let ev = if flow.state == State::Playing { ev } else { scale_event(&ev, ui_s) };
            // The camp script counts the team and follows the map's choice (#163 / #164).
            let mut relink = false;
            match flow.state {
                State::Cinematic => {
                    if let Some(c) = cinematic.as_mut() {
                        c.handle_event(&ev);
                    }
                }
                State::Menu | State::Paused => {
                    if !menu.is_capturing_input()
                        && matches!(ev, Event::KeyDown { scancode: Some(sc), repeat: false, .. } if active_bindings.action_for(sc) == Some(BindAction::QuickLoad))
                    {
                        pending.push(flow.on_ui(&UiAction::LoadSlot(SaveSlot::Quicksave)));
                    } else if let Some(a) = menu.handle_event(&ev, &sys, audio.as_mut()) {
                        if let UiAction::RunCheat(code) = &a {
                            // Options → Cheats [eng]: the code, run on the paused mission.
                            if let Some(s) = session.as_mut()
                                && flow.state == State::Paused
                            {
                                let r = s.run_cheat(code, &mut flow, &mut dbg);
                                menu.cheat_status = r.lines.clone();
                                menu.cheat_toggles = s.cheat_toggles(&dbg);
                                if r.close {
                                    // `WINNER`: back to the mission so the victory plays.
                                    pending.push(flow.on_ui(&UiAction::ResumeGame));
                                }
                            }
                        } else {
                            pending.push(flow.on_ui(&a));
                        }
                    }
                    if menu.screen == MenuScreen::Cheats
                        && let Some(s) = session.as_ref()
                    {
                        menu.cheat_toggles = s.cheat_toggles(&dbg);
                    }
                }
                State::Briefing => {
                    let start_now = match ev {
                        Event::KeyDown { keycode: Some(Keycode::Return | Keycode::KpEnter | Keycode::Space), repeat: false, .. } => true,
                        Event::MouseButtonUp { mouse_btn: MouseButton::Left, x, y, .. } => game::hit(&briefing_buttons, x, y).is_some(),
                        Event::KeyDown { keycode: Some(Keycode::Escape), repeat: false, .. } => {
                            pending.push(flow.on_ui(&UiAction::QuitToMainMenu));
                            false
                        }
                        _ => false,
                    };
                    if start_now {
                        flow.briefing_closed();
                    }
                }
                State::CampaignMap => match ev {
                    Event::MouseButtonUp { mouse_btn: MouseButton::Left, x, y, .. } => match campaign_map::hit_test(&map_hits, x, y) {
                        Some(MapHit::Mission(i)) => flow.map_select(i),
                        Some(h) => {
                            pending.push(flow.map_click(h));
                            relink = true;
                        }
                        None => {}
                    },
                    Event::KeyDown { keycode: Some(Keycode::Return | Keycode::KpEnter), repeat: false, .. } => {
                        pending.push(flow.map_confirm(true));
                        relink = true;
                    }
                    Event::KeyDown { keycode: Some(Keycode::Escape | Keycode::M), repeat: false, .. } => flow.map_close(),
                    _ => {}
                },
                State::ProductionReport => {
                    let close = match ev {
                        Event::KeyDown {
                            keycode: Some(Keycode::Return | Keycode::KpEnter | Keycode::Space | Keycode::Escape),
                            repeat: false,
                            ..
                        } => true,
                        Event::MouseButtonUp { mouse_btn: MouseButton::Left, x, y, .. } => {
                            game::hit(&report_buttons, x, y).is_some()
                        }
                        _ => false,
                    };
                    if close {
                        flow.close_production_report();
                    }
                }
                State::TeamSelect => {
                    let hit = match ev {
                        Event::MouseButtonUp { mouse_btn: MouseButton::Left, x, y, .. } => campaign_map::hit_test(&team_hits, x, y),
                        Event::KeyDown { keycode: Some(Keycode::Return | Keycode::KpEnter), repeat: false, .. } => Some(TeamHit::Send),
                        Event::KeyDown { keycode: Some(Keycode::Escape), repeat: false, .. } => Some(TeamHit::Back),
                        // The portrait grid scrolls (wheel, arrow keys, the arrows) when the band overflows it.
                        Event::MouseWheel { y, .. } if y != 0.0 => Some(if y > 0.0 { TeamHit::ScrollUp } else { TeamHit::ScrollDown }),
                        Event::KeyDown { keycode: Some(Keycode::Up | Keycode::PageUp), .. } => Some(TeamHit::ScrollUp),
                        Event::KeyDown { keycode: Some(Keycode::Down | Keycode::PageDown), .. } => Some(TeamHit::ScrollDown),
                        _ => None,
                    };
                    match hit {
                        Some(TeamHit::Member(b)) => {
                            flow.team_toggle(b);
                            relink = true;
                        }
                        Some(h @ (TeamHit::ScrollUp | TeamHit::ScrollDown)) => {
                            if team_hits.iter().any(|t| t.action == h) {
                                flow.team_scroll_by(if h == TeamHit::ScrollUp { -1 } else { 1 });
                            }
                        }
                        Some(TeamHit::Back) => {
                            flow.team_back();
                            relink = true;
                        }
                        Some(TeamHit::AutoJobs) => flow.toggle_auto_jobs(),
                        Some(TeamHit::Send) => {
                            // Recruits / experiences / gang changes made in the camp go back to the
                            // campaign first, only when the team really leaves (the script's HQ link is
                            // consumed; the screen's selection stays the team).
                            if flow.team_send_ready()
                                && !flow.campaign.as_ref().is_some_and(|c| c.sending_men)
                                && let Some(s) = session.as_mut()
                                && let Some(rt) = s.script.as_mut()
                            {
                                flow.absorb_script(rt, &s.scene);
                            }
                            pending.push(match session.as_mut() {
                                Some(s) if s.script.is_some() => {
                                    flow.team_send_from_camp(s.script.as_mut().expect("checked"), &mut s.scene)
                                }
                                _ => flow.team_send(),
                            });
                        }
                        None => {}
                    }
                }
                State::Playing => {
                    if playing_shortcut(session.as_mut(), &ev, &mut flow, &mut dbg) {
                    } else if let Some(s) = session.as_mut()
                        && let Some(a) = s.handle_event(&ev, &sys, &mut dbg, keyboard.mod_state() | pad_mods, start.elapsed().as_millis() as u64, view, &active_bindings)
                    {
                        pending.push(flow.on_ui(&a));
                    }
                    if flow.state != State::Playing && let Some(s) = session.as_mut() {
                        s.cancel_play_input();
                    }
                }
                State::Outcome(o) => {
                    let on_debrief = flow.outcome_page == OutcomePage::Debrief
                        && flow
                            .mission
                            .as_deref()
                            .is_some_and(|m| game::outcome_text(&sys, m, o).is_some());
                    let choice = match ev {
                        Event::KeyDown {
                            keycode: Some(Keycode::Return | Keycode::KpEnter | Keycode::Space),
                            repeat: false,
                            ..
                        } => {
                            if on_debrief {
                                Some(OutcomeChoice::Continue)
                            } else {
                                flow.outcome_choices().first().copied()
                            }
                        }
                        Event::KeyDown { keycode: Some(Keycode::R), repeat: false, .. } if !on_debrief => {
                            Some(OutcomeChoice::Retry)
                        }
                        Event::KeyDown { keycode: Some(Keycode::Escape), repeat: false, .. } => {
                            if on_debrief {
                                Some(OutcomeChoice::Continue)
                            } else {
                                Some(OutcomeChoice::Menu)
                            }
                        }
                        Event::MouseButtonUp { mouse_btn: MouseButton::Left, x, y, .. } => {
                            game::hit(&outcome_buttons, x, y)
                        }
                        _ => None,
                    };
                    if let Some(c) = choice {
                        pending.push(flow.choose(c));
                    }
                }
                State::Quit => break 'main,
            }
            if relink && let Some(rt) = session.as_mut().and_then(|s| s.script.as_mut()) {
                flow.relink_hq(rt);
            }
        }
        for cmd in std::mem::take(&mut pending) {
            match cmd {
                Command::None => {}
                Command::NewCampaign(ref name) | Command::Load(ref name) => {
                    if matches!(cmd, Command::NewCampaign(_)) {
                        flow.set_campaign_difficulty(difficulty_to_level(menu.settings.difficulty));
                        if let Some(c) = flow.campaign.as_ref() {
                            warn("saving campaign", save_campaign_progress(c));
                        }
                        menu.set_campaign(flow.campaign.as_ref());
                    }
                    session = None;
                    let title = mission_title(&sys, name);
                    let progress = loading_progress(&mut canvas, &mut tex, loading_screen.as_ref(), title);
                    match Session::load_with_progress(args, gd, bank, &creator, &mut sys, name, view, &menu.settings, Some(&flow), progress) {
                        Ok(s) => {
                            if let Some(a) = audio.as_mut() {
                                start_level_audio(a, &s.scene, s.music.initial_track());
                            }
                            // Named TOTO PCs heal the band member they are built on (`0x4a1079`).
                            flow.heal_toto_members(&s.scene);
                            session = Some(s);
                            if args.skip_briefing {
                                flow.briefing_closed();
                            }
                        }
                        Err(e) => {
                            eprintln!("error: cannot load {name}: {e:#}");
                            if let Command::OpenMenu(m) = flow.load_failed() {
                                menu.open(m);
                            }
                        }
                    }
                }
                Command::SaveToSlot(slot) => {
                    if let Some(s) = session.as_ref() {
                        let music = audio.as_ref().and_then(|a| a.current_music());
                        let diff = level_to_difficulty(s.scene.difficulty());
                        match s.save_to_slot(slot, &sys, &flow, diff, music) {
                            Ok(()) => {
                                eprintln!("saved {} (tick {})", slot.display_name(), s.sim_tick);
                                menu.refresh_save_slots();
                                let msg = if slot == SaveSlot::Autosave {
                                    "Autosaved".to_string()
                                } else {
                                    non_empty_menu_text(&sys, 256, "Mission saved!")
                                };
                                toast = Some((msg, Instant::now()));
                            }
                            Err(e) => {
                                eprintln!("error: saving {}: {e:#}", slot.display_name());
                                toast = Some((format!("Save failed: {e}"), Instant::now()));
                            }
                        }
                    }
                }
                Command::LoadSave(_) | Command::Rewind => {
                    // F6 loads the newest snapshot a few seconds old; the older ones go to the new session.
                    let mut history = None;
                    let (label, loaded) = match cmd {
                        Command::LoadSave(slot) => (slot.display_name(), load_from_slot(slot)),
                        _ => match session.as_mut().map(|s| (s.time, s.take_rewind())) {
                            Some((now, Some((t, bytes)))) => {
                                history = session.as_mut().map(|s| std::mem::take(&mut s.rewind));
                                (format!("rewind {:.0} s", now - t), rhviewer::save::mission::decode_mission_save(&bytes))
                            }
                            _ => {
                                toast = Some(("Nothing to rewind to yet".to_string(), Instant::now()));
                                continue;
                            }
                        },
                    };
                    match loaded.and_then(|decoded| {
                        let title = mission_title(&sys, &decoded.header.mission_name);
                        let progress = loading_progress(&mut canvas, &mut tex, loading_screen.as_ref(), title);
                        Session::load_saved_with_progress(args, gd, bank, &creator, &mut sys, &decoded, view, &menu.settings, flow.campaign.as_ref(), progress)
                            .map(|(s, st)| (decoded.header, decoded.campaign, s, st))
                    }) {
                        Ok((hdr, snapshot, mut s, st)) => {
                            flow.save_loaded(hdr.mission_name.clone(), hdr.in_campaign, snapshot);
                            s.set_campaign_money(&flow);
                            flow.name_heroes(&mut s.scene);
                            s.sync_hud(&sys);
                            if let Some(a) = audio.as_mut() {
                                resume_level_audio(a, &s.scene, s.music.initial_track(), st.music_track.as_deref(), st.music_pos_secs);
                            }
                            eprintln!("loaded {label} ({}, tick {})", hdr.mission_name, s.sim_tick);
                            let msg = if let Some(h) = history {
                                s.rewind = h;
                                format!("Back {}", label.trim_start_matches("rewind "))
                            } else {
                                non_empty_menu_text(&sys, 257, "Mission loaded!")
                            };
                            toast = Some((msg, Instant::now()));
                            session = Some(s);
                        }
                        Err(e) => {
                            eprintln!("error: loading {label}: {e:#}");
                            toast = Some((format!("Load failed: {e}"), Instant::now()));
                            if flow.state == State::Menu
                                && let Command::OpenMenu(m) = flow.load_failed()
                            {
                                menu.open(m);
                            }
                        }
                    }
                }
                Command::Unload => {
                    session = None;
                    menu.set_campaign(flow.campaign.as_ref());
                    menu.open(MenuScreen::Main);
                    if let Some(a) = audio.as_mut() {
                        stop_level_audio(a);
                    }
                }
                Command::OpenMenu(m) => menu.open(m),
                Command::PlayCinematic(name) => {
                    if let Some(a) = audio.as_mut() {
                        stop_level_audio(a);
                        // Before the movie's own sound starts.
                        a.set_scene(SoundScene::Movie);
                    }
                    // Without the movie (or binkw32.dll) the cinematic is skipped and the flow carries on.
                    let hd = menu.settings.hd_backgrounds.then(rhviewer::hdpack::default_root).flatten();
                    match rhviewer::video::Cinematic::open_with_audio(gd, &name, audio.as_ref(), hd.as_deref()) {
                        Ok(c) if !c.finished() => cinematic = Some(c),
                        Ok(_) => pending.push(flow.cinematic_done()),
                        Err(e) => {
                            eprintln!("warning: cinematic {name}: {e:#}");
                            pending.push(flow.cinematic_done());
                        }
                    }
                }
                Command::ApplySettings(s) => {
                    apply_settings(&s, audio.as_mut(), &mut dbg.opts);
                    tex.color_palette = s.color_palette;
                    tex.set_hd(s.hd_backgrounds, None);
                    sys.set_remade(s.remade_art);
                    tex.reduced_flashes = s.reduced_flashes;
                    sync_difficulty(&mut flow, s.difficulty);
                    if let Some(x) = session.as_mut() {
                        x.apply_graphics_settings(&s);
                    }
                    if let Some(p) = profile_store.active_mut() {
                        p.difficulty = difficulty_to_level(s.difficulty);
                    }
                    menu.set_profiles(profile_store.profiles.clone(), profile_store.active_id);
                    warn("saving profiles", profile_store.save());
                    warn("saving settings", save_settings(&s));
                }
                Command::SelectProfile(id) => {
                    if profile_store.select(id) {
                        set_active_profile(Some(id));
                        let _ = profile_store.save();
                        reload_active_profile(gd, args.seed, &mut profile_store, &mut menu, &mut flow, &mut dbg, audio.as_mut());
                    }
                }
                Command::CreateProfile { name, difficulty } => {
                    if let Some(root) = profiles_root() {
                        match profile_store.create_in(&root, &name, difficulty_to_level(difficulty)) {
                            Ok(p) => {
                                let new_id = p.id;
                                set_active_profile(Some(new_id));
                                let _ = profile_store.save();
                                reload_active_profile(gd, args.seed, &mut profile_store, &mut menu, &mut flow, &mut dbg, audio.as_mut());
                            }
                            Err(e) => eprintln!("warning: create profile: {e:#}"),
                        }
                    }
                }
                Command::RenameProfile { id, name } => {
                    if profile_store.rename(id, &name) {
                        let _ = profile_store.save();
                        menu.set_profiles(profile_store.profiles.clone(), profile_store.active_id);
                    }
                }
                Command::DeleteProfile(id) => {
                    if let Some(root) = profiles_root() {
                        let was_active = profile_store.active_id == id;
                        match profile_store.delete_in(&root, id) {
                            Ok(true) => {
                                set_active_profile(Some(profile_store.active_id));
                                let _ = profile_store.save();
                                if was_active {
                                    reload_active_profile(gd, args.seed, &mut profile_store, &mut menu, &mut flow, &mut dbg, audio.as_mut());
                                } else {
                                    menu.set_profiles(profile_store.profiles.clone(), profile_store.active_id);
                                }
                            }
                            Ok(false) => {}
                            Err(e) => eprintln!("warning: delete profile: {e:#}"),
                        }
                    }
                }
                Command::Quit => break 'main,
            }
        }
        profile::end(Stage::Events, t_events);
        let t_update = profile::start();
        let now = Instant::now();
        // The benchmark steps a fixed 60 Hz so every run simulates and draws the same frames.
        let dt = if args.bench { 1.0 / 60.0 } else { now.duration_since(last).as_secs_f64().min(0.25) };
        last = now;
        if flow.state == State::Menu {
            menu.update(dt);
        }
        if flow.state == State::Cinematic {
            if let Some(c) = cinematic.as_mut() {
                c.update(dt);
            }
            if cinematic.as_ref().is_none_or(|c| c.finished()) {
                cinematic = None;
                pending.push(flow.cinematic_done());
            }
        }
        // Every campaign step (map pick, team sent, mission start / end) is kept in campaign.toml.
        if std::mem::take(&mut flow.campaign_dirty)
            && let Some(c) = flow.campaign.as_ref()
        {
            warn("saving campaign", save_campaign_progress(c));
            sync_profiles(&mut profile_store, &mut menu, &flow, true);
        }
        if flow.state == State::Playing
            && let Some(s) = session.as_mut()
        {
            let ks = events.keyboard_state();
            s.fov_held = !s.fov_toggle && active_bindings.is_pressed(&ks, BindAction::DisplayFov);
            let pad_mods = pads.mapper.held_mods();
            s.shift_held = ks.is_scancode_pressed(Scancode::LShift) || ks.is_scancode_pressed(Scancode::RShift) || shift_held(pad_mods);
            s.ctrl_held = ks.is_scancode_pressed(Scancode::LCtrl) || ks.is_scancode_pressed(Scancode::RCtrl) || ctrl_held(pad_mods);
            s.follow_script_zoom(view);
            s.step_zoom(view, dt as f32);
            if !s.popup_open() {
                let fast = if s.shift_held { 3.0 } else { 1.0 };
                let step = 700.0 * fast * dt as f32 / s.cam.zoom;
                // Arrows / keypad scroll as a fallback only while not bound to another action.
                let free = |sc: Scancode| ks.is_scancode_pressed(sc) && active_bindings.action_for(sc).is_none();
                let locked = s.input_locked();
                let held = |a, arrow, kp| (!locked && (active_bindings.is_pressed(&ks, a) || free(arrow) || free(kp))) as i32;
                let right = held(BindAction::ScrollRight, Scancode::Right, Scancode::Kp6);
                let left = held(BindAction::ScrollLeft, Scancode::Left, Scancode::Kp4);
                let down = held(BindAction::ScrollDown, Scancode::Down, Scancode::Kp2);
                let up = held(BindAction::ScrollUp, Scancode::Up, Scancode::Kp8);
                // The gamepad's right stick scrolls as well [eng].
                let (px, py) = if locked { (0.0, 0.0) } else { pads.mapper.camera_scroll() };
                s.cam.x += step * ((right - left) as f32 + px);
                s.cam.y += step * ((down - up) as f32 + py);
                if !dbg.frozen && !s.paused {
                    s.advance(dt, view);
                    s.step_reinforcements(&mut flow, gd);
                    s.step_quick_action();
                    let music = audio.as_ref().and_then(|a| a.current_music());
                    if s.keep_history(&sys, &flow, music) {
                        pending.push(Command::SaveToSlot(SaveSlot::Autosave));
                    }
                }
            }
            if args.bench {
                let k = *bench_frame.get_or_insert_with(|| {
                    profile::reset();
                    0
                });
                if let Some(rt) = s.script.as_mut() {
                    rt.popup_auto_close.get_or_insert(50);
                }
                // Measure play, not a dialogue held open.
                while s.dialogue_menu_open() {
                    s.dialogue_skip_line();
                }
                let frames = (args.bench_seconds * 60.0).round().max(1.0);
                let map = (s.scene.backdrop.width, s.scene.backdrop.height);
                s.cam = profile::bench_camera(k as f32 / frames as f32, map, view, s.zoom_range(view));
                s.zoom_goal = None;
                if args.bench_overlays {
                    (s.hud.show_enemy_fov, s.hud.show_walk_overlay) = (true, true);
                    s.sel.heroes = s.scene.heroes();
                }
            }
            s.set_campaign_money(&flow);
            // Sherwood HQ campaign button ("Select mission" / "Select team", `Hud::hq_campaign`).
            s.hud.hq_campaign = flow.in_hq().then(|| flow.campaign.as_ref().is_some_and(|c| c.chosen.is_some()));
            if flow.state == State::Playing
                && let Some(rt) = s.script.as_mut()
            {
                // Attack missions end on coats of arms (`WinBlazon` → `FUN_004e3220(1)`).
                flow.check_blazon_victory(rt, &s.scene);
            }
            s.sync_hud(&sys);
            if let Some(msg) = s.take_lucky_notice(&sys) {
                toast = Some((msg, Instant::now()));
            }
            // Arrival in Sherwood: where the mission map and the production report are [eng].
            if flow.state == State::Playing
                && let Some(msg) = flow.camp_notice.take()
            {
                toast = Some((msg, Instant::now()));
            }
            if !s.popup_open() {
                if let Some(o) = s.outcome()
                    && flow.in_hq()
                {
                    // The camp has no outcome screen: its deployment objectives done = the team leaves.
                    if let Some(rt) = s.script.as_mut() {
                        rt.host.outcome = None;
                        if o == Outcome::Victory {
                            flow.absorb_script(rt, &s.scene);
                            if flow.campaign.as_ref().is_some_and(|c| c.chosen.is_some() && c.team_complete()) {
                                pending.push(flow.advance_campaign());
                            }
                        }
                    }
                } else if flow.in_hq()
                    && s.script.as_mut().is_some_and(|rt| std::mem::take(&mut rt.host.production_report_requested))
                {
                    flow.open_production_report(State::Playing);
                } else if let Some(o) = flow.mission_end(&s.scene, s.script.as_mut()) {
                    eprintln!("mission {:?}: {o:?}", flow.mission);
                    let restored = flow.finish_mission(&mut s.scene, s.script.as_mut(), o);
                    for h in restored {
                        s.queue_clover_bark(h);
                    }
                    s.sync_hud(&sys);
                    s.jingles = vec![if o == Outcome::Victory { jingle::WON } else { jingle::LOST }];
                    if flow.in_campaign
                        && let Some(c) = flow.campaign.as_ref()
                    {
                        warn("saving campaign", save_campaign_progress(c));
                        menu.set_campaign(Some(c));
                    }
                }
            }
            if let Some(a) = audio.as_mut() {
                if let Some(rt) = s.script.as_mut() {
                    for ev in rt.take_sound_events() {
                        a.handle_script_sound(&ev);
                    }
                }
                a.set_camera_zoom(s.cam.zoom);
                a.update(s.cam.center(view), s.tick());
                s.update_music(a);
                s.flush_audio(a, &sys);
            } else {
                s.discard_audio();
            }
        }
        if let Some(a) = audio.as_mut() {
            // The debriefing text still has the mission's sounds and its jingle, the statistics the menu's
            // (`0x50fdf8`) [bin].
            let debrief = flow.outcome_page == OutcomePage::Debrief;
            a.set_scene(match flow.state {
                State::Cinematic => SoundScene::Movie,
                State::Menu | State::Paused | State::Quit => SoundScene::Menu,
                State::Outcome(_) if !debrief => SoundScene::Menu,
                _ => SoundScene::Mission,
            });
        }
        // Dialogue ducking follows the `RHMenuDialogue` lifetime (`FUN_005a99b0` / `FUN_005a99c0`).
        if let Some(a) = audio.as_ref() {
            let duck = flow.state == State::Playing && session.as_ref().is_some_and(|s| s.dialogue_menu_open());
            if a.dialogue_ducking() != duck {
                a.set_dialogue_ducking(duck);
            }
        }
        profile::end(Stage::Update, t_update);
        let t_draw = profile::start();
        let mouse_ui = ui_point(mouse, ui_s);
        let mut ui = Ui { canvas: &mut canvas, tex: &mut tex, sys: &sys };
        match (flow.state, session.as_mut()) {
            (State::Cinematic, _) => {
                ui.canvas.set_draw_color(sdl3::pixels::Color::RGB(0, 0, 0));
                ui.canvas.clear();
                if let Some(c) = cinematic.as_ref() {
                    c.draw_cached(ui.canvas, &mut video_cache)?;
                }
            }
            (State::Menu, _) | (_, None) => {
                ui.canvas.set_draw_color(sdl3::pixels::Color::RGB(0, 0, 0));
                ui.canvas.clear();
                menu.mouse_pos = mouse_ui;
                ui.scaled(ui_s, |ui| menu.draw(ui, ui_tick))?;
            }
            (State::Quit, _) => break 'main,
            (state, Some(s)) => {
                s.draw(&mut ui, &dbg, state == State::Playing, ui_tick)?;
                // A screen over the mission, in UI scale, with the cursor on top.
                let mut screen = |draw: &mut dyn FnMut(&mut Ui<_>) -> Result<()>| {
                    ui.scaled(ui_s, |ui| {
                        draw(ui)?;
                        draw_cursor(ui, mouse_ui, ui_tick)
                    })
                };
                match state {
                    State::Briefing => screen(&mut |ui| {
                        briefing_buttons = game::draw_briefing(ui, &s.scene.mission_name, mouse_ui)?;
                        Ok(())
                    })?,
                    State::CampaignMap | State::TeamSelect => screen(&mut |ui| {
                        let Some(camp) = flow.campaign.as_ref() else { return Ok(()) };
                        if state == State::CampaignMap {
                            map_hits = campaign_map::draw_campaign_map(ui, camp, flow.map_pick, flow.in_hq(), flow.report_button(), mouse_ui, ui_tick)?;
                        } else {
                            team_hits = campaign_map::draw_team_select(ui, camp, flow.notice.as_deref(), mouse_ui, flow.team_scroll)?;
                        }
                        Ok(())
                    })?,
                    State::ProductionReport => screen(&mut |ui| {
                        report_buttons = game::draw_production_report(ui, &flow, mouse_ui)?;
                        Ok(())
                    })?,
                    State::Outcome(o) => screen(&mut |ui| {
                        outcome_buttons = game::draw_outcome(ui, &flow, o, mouse_ui)?;
                        Ok(())
                    })?,
                    State::Paused => {
                        menu.mouse_pos = mouse_ui;
                        ui.scaled(ui_s, |ui| menu.draw(ui, ui_tick))?;
                    }
                    _ => {}
                }
            }
        }
        if let Some((msg, at)) = toast.as_ref() {
            // Long messages (e.g. the Sherwood arrival hint) stay up longer: 2.5 s + ~1 s per 15 chars, max 8 s.
            let ttl = (2.5 + msg.chars().count() as f32 / 15.0).min(8.0);
            if at.elapsed().as_secs_f32() >= ttl {
                toast = None;
            } else {
                ui.scaled(ui_s, |ui| draw_toast(ui, msg))?;
            }
        }
        profile::end(Stage::Draw, t_draw);
        let bench_frames = (args.bench_seconds * 60.0).round().max(1.0) as u32;
        let bench_done = bench_frame.is_some_and(|k| k + 1 >= bench_frames);
        if let (Some(k), Some(out)) = (bench_frame, args.bench_shot.as_deref())
            && let Some(path) = profile::bench_shot_path(out, k, bench_frames)
        {
            warn("bench shot", save_canvas_png(&canvas, &path));
        }
        if profile::enabled() {
            // SAFETY: plain FFI call on a live renderer.
            profile::time(Stage::Flush, || unsafe { sdl3::sys::render::SDL_FlushRenderer(canvas.raw()) });
            if profile::gpu_sync() {
                profile::time(Stage::GpuSync, || canvas.read_pixels(Some(sdl3::rect::Rect::new(0, 0, 1, 1))).map(drop))?;
            }
        }
        profile::time(Stage::Present, || canvas.present());
        profile::frame_end();
        if let Some(k) = bench_frame.as_mut() {
            *k += 1;
        }
        if bench_done {
            break 'main;
        }
        let title = match (&flow.mission, flow.state) {
            (Some(m), State::Playing) if dbg.keys => {
                let c = session.as_ref().map_or((0.0, 0.0), |s| s.cam.center(view));
                format!("Robin Hood — {m} — centre {:.0},{:.0} [debug]", c.0, c.1)
            }
            (Some(m), _) => format!("Robin Hood — {m}"),
            (None, _) => "Robin Hood: The Legend of Sherwood".to_string(),
        };
        if canvas.window().title() != title {
            let _ = canvas.window_mut().set_title(&title);
        }
    }
    if let Some(summary) = profile::finish() {
        eprintln!("{summary}");
    }
    Ok(())
}

/// Show the loading screen immediately, then refresh at most ten times a second.
/// A present can wait for vsync, often longer than the remaining load steps.
fn loading_progress<'a, 'tc, T: RenderTarget>(
    canvas: &'a mut Canvas<T>,
    tex: &'a mut UiTextures<'tc, T::Context>,
    screen: Option<&'a LoadingScreen>,
    title: Option<String>,
) -> impl FnMut(&TextSystem, f32, usize) + 'a {
    let mut last_present: Option<Instant> = None;
    move |sys, progress, step| {
        if last_present.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(100)) {
            return;
        }
        let ui = &mut Ui { canvas: &mut *canvas, tex: &mut *tex, sys };
        if screen.is_some_and(|ls| ls.draw(ui, progress, step, title.as_deref()).is_ok()) {
            ui.canvas.present();
            last_present = Some(Instant::now());
        }
    }
}

fn arm_bow_out_of_range<C>(s: &mut Session<'_, C>, size: (u32, u32)) -> Result<(f32, f32)> {
    let tick = s.tick();
    let h = s
        .scene
        .heroes()
        .into_iter()
        .find(|&h| (0..3).any(|k| s.scene.slot_order(h, k) == Some(Order::Shoot)))
        .context("no hero with a bow")?;
    s.sel.heroes = vec![h];
    s.armed = Some(Order::Shoot);
    let hf = s.scene.feet_of(h);
    let mut vs: Vec<usize> = s
        .scene
        .actions
        .npcs
        .keys()
        .copied()
        .filter(|&v| {
            !s.scene.sprites[v].hidden && s.scene.can_order(h, Order::Shoot, v).is_ok() && !s.scene.target_in_bow_range(h, v)
        })
        .collect();
    vs.sort_by_key(|&v| rhviewer::actions::bow_dist(hf, s.scene.feet_of(v)) as i64);
    for v in vs {
        let f = s.scene.feet_of(v);
        for dy in [20.0, 30.0, 40.0, 10.0] {
            let p = (f.0, f.1 - dy);
            if game::pick_npc(&s.scene, p, tick) == Some(v) {
                let zoom = s.cam.zoom;
                s.cam = rhviewer::render::Camera::centered_on(((hf.0 + p.0) * 0.5, (hf.1 + p.1) * 0.5), size, zoom);
                s.cam.clamp((s.scene.backdrop.width, s.scene.backdrop.height), size);
                return Ok(((p.0 - s.cam.x) * s.cam.zoom, (p.1 - s.cam.y) * s.cam.zoom));
            }
        }
    }
    bail!("no character out of bow range to aim at")
}

fn draw_cursor<T: RenderTarget>(ui: &mut Ui<T>, at: (f32, f32), tick: u64) -> Result<()> {
    ui.cursor(rhviewer::ui::CursorKind::Default.cur_id(), at.0 as i32, at.1 as i32, tick)
}

fn ui_screenshot(args: &Args, gd: &Gd, bank: &SpriteBank, name: &str, out: &Path) -> Result<()> {
    let mut canvas = Canvas::from_surface(Surface::new(args.size.0, args.size.1, PixelFormat::RGBA32)?)?;
    let creator = canvas.texture_creator();
    let mut sys = TextSystem::load(gd)?;
    let mut tex = UiTextures::new(&creator);
    let palette = if args.colorblind { ColorPalette::ColorBlind } else { ColorPalette::Standard };
    tex.color_palette = palette;
    tex.set_hd(args.hd_characters, None);
    let mouse = args.mouse.unwrap_or((args.size.0 as f32 * 0.5, args.size.1 as f32 * 0.5));
    let dbg = Debug {
        opts: DrawOptions { overlay: args.overlay, labels: false, color_palette: palette, ..Default::default() },
        graph: args.graph,
        ..Default::default()
    };
    let menu_screen = match name {
        "menu" => Some(MenuScreen::Main),
        "select" => Some(MenuScreen::MissionSelect),
        "options" | "options-graphics" | "options-game" | "options-accessibility" => Some(MenuScreen::Options),
        "saveload" | "load" => Some(MenuScreen::SaveLoad),
        "profiles" => Some(MenuScreen::Profiles),
        "movies" => Some(MenuScreen::Movies),
        "credits" => Some(MenuScreen::Credits),
        "cheats" => Some(MenuScreen::Cheats),
        "shortcuts" => Some(MenuScreen::Shortcuts),
        _ => None,
    };
    let mut menu = Menu::with_screen(gd, &sys, menu_screen.unwrap_or(MenuScreen::Pause))?;
    menu.settings.color_palette = palette;
    if let Some(tab) = ["options-graphics", "options-game", "options-accessibility"].iter().position(|&n| n == name) {
        menu.open_options(tab + 1);
    }
    if menu_screen == Some(MenuScreen::SaveLoad) {
        menu.open_save_load(SaveLoadMode::Load);
    }
    if menu_screen == Some(MenuScreen::Credits) {
        menu.credits_scroll = 420.0;
    }
    macro_rules! screen {
        () => {
            Ui { canvas: &mut canvas, tex: &mut tex, sys: &sys }
        };
    }
    let ui_s = menu.settings.ui_scale.factor(args.size);
    let mouse_ui = ui_point(mouse, ui_s);
    menu.set_view_size((args.size.0 as f32 / ui_s).round() as u32, (args.size.1 as f32 / ui_s).round() as u32);
    menu.mouse_pos = mouse_ui;
    if menu_screen.is_some() {
        screen!().scaled(ui_s, |ui| menu.draw(ui, 0))?;
        return save_png(&canvas, out);
    }
    if name == "loading" {
        let ls = LoadingScreen::load(gd)?;
        let title = args
            .mission
            .as_deref()
            .and_then(|m| game::briefing_text(&sys, m).map(|(t, _, _)| t))
            .filter(|t| !t.is_empty());
        ls.draw(&mut screen!(), 0.6, loading::STEP_SCRIPTS, title.as_deref().or(Some("Lincoln")))?;
        return save_png(&canvas, out);
    }
    if name == "camp" {
        return camp_screenshot(args, gd, bank, out, (&mut canvas, &creator, &mut sys, &mut tex), &menu.settings);
    }
    if matches!(name, "map" | "team" | "team-big") {
        return campaign_screenshot(args, gd, bank, name, out, (&mut canvas, &creator, &mut sys, &mut tex), mouse, &menu.settings);
    }
    let Some(mission) = args.mission.as_deref() else { bail!("--ui {name} needs a MISSION") };
    let mut s = Session::load(args, gd, bank, &creator, &mut sys, mission, args.size, &menu.settings, None)?;
    if let Some(rt) = s.script.as_mut() {
        rt.popup_auto_close = Some(50);
    }
    if let Some(target) = args.order {
        let h = *s.scene.heroes().get(args.hero).context("--hero")?;
        s.sel.heroes = vec![h];
        s.scene.order_move(&[h], target, args.run);
    }
    s.advance(args.time, args.size);
    s.hud.ui_scale = s.ui_scale;
    let mouse = if name == "hud-bow" { arm_bow_out_of_range(&mut s, args.size)? } else { mouse };
    s.hud.mouse_pos = ui_point(mouse, s.ui_scale);
    s.sync_hud(&sys);
    if name == "hud-band" {
        // A Sherwood-sized band (18 portraits, the mission's heroes repeated) with the last one
        // selected: the portrait carousel scrolls to it.
        let base = s.hud.heroes.clone();
        while !base.is_empty() && s.hud.heroes.len() < 18 {
            let mut h = base[s.hud.heroes.len() % base.len()].clone();
            h.sprite_idx = 100_000 + s.hud.heroes.len();
            h.selected = false;
            s.hud.heroes.push(h);
        }
        for h in &mut s.hud.heroes {
            h.selected = false;
        }
        if let Some(last) = s.hud.heroes.last_mut() {
            last.selected = true;
            let id = last.sprite_idx;
            s.hud.follow_selection(&[id]);
        }
    }
    let mut flow = GameFlow::new(load_campaign(gd, Some(1)));
    let in_campaign = flow.campaign.as_ref().is_some_and(|c| c.next().is_some_and(|n| n.file.eq_ignore_ascii_case(mission)));
    flow.start_mission(mission, in_campaign);
    let outcome = match name {
        "victory" | "stats" => Some(Outcome::Victory),
        "defeat" | "stats-defeat" => Some(Outcome::Defeat),
        _ => None,
    };
    if let Some(o) = outcome {
        flow.briefing_closed();
        flow.finish_mission(&mut s.scene, s.script.as_mut(), o);
        if name.starts_with("stats") {
            flow.advance_outcome_page();
        }
    } else if name == "production-report" {
        flow.open_production_report(State::CampaignMap);
    } else if !matches!(name, "briefing" | "hud" | "hud-bow" | "hud-band" | "pause") {
        bail!("unknown --ui screen {name:?}");
    }
    let mut ui = screen!();
    let hud = name.starts_with("hud");
    s.draw(&mut ui, &dbg, hud, 0)?;
    match (name, outcome) {
        ("briefing", _) => {
            game::draw_briefing(&mut ui, mission, mouse)?;
        }
        ("pause", _) => ui.scaled(ui_s, |ui| menu.draw(ui, 0))?,
        (_, Some(o)) => {
            game::draw_outcome(&mut ui, &flow, o, mouse)?;
        }
        ("production-report", _) => {
            game::draw_production_report(&mut ui, &flow, mouse)?;
        }
        _ => {}
    }
    if !hud && name != "pause" {
        draw_cursor(&mut ui, mouse, 0)?;
    }
    save_png(&canvas, out)
}

type ShotCtx<'a, 'tc> = (
    &'a mut Canvas<Surface<'static>>,
    &'tc TextureCreator<sdl3::surface::SurfaceContext<'static>>,
    &'a mut TextSystem,
    &'a mut UiTextures<'tc, sdl3::surface::SurfaceContext<'static>>,
);

#[allow(clippy::too_many_arguments)]
fn campaign_screenshot<'tc>(args: &Args, gd: &Gd, bank: &'tc SpriteBank, ui: &str, out: &Path, ctx: ShotCtx<'_, 'tc>, mouse: (f32, f32), settings: &MenuSettings) -> Result<()> {
    use rhviewer::campaign::Destination;
    let (canvas, creator, sys, tex) = ctx;
    let mut c = load_campaign(gd, Some(1)).context("campaign")?;
    c.reset(1);
    for _ in 0..40 {
        match c.advance() {
            Destination::Hq
                if (ui == "map" && c.map_marks().len() >= 3)
                    || (ui != "map" && c.offer.iter().any(|&i| !c.missions[i].required_skills.is_empty())) =>
            {
                break;
            }
            Destination::Hq => {
                let Some(p) = c.map_marks().first().map(|m| m.mission) else { break };
                c.choose(p, true);
                if let Destination::Mission(i) = c.advance() {
                    let id = c.missions[i].id.clone();
                    c.complete(&id);
                }
            }
            Destination::Mission(i) => {
                let id = c.missions[i].id.clone();
                c.complete(&id);
            }
            Destination::Finished => break,
        }
    }
    c.band_from_history();
    if ui == "team-big" {
        while c.band.len() < 10 {
            let p = 7 + (c.band.len() % 3) as u32;
            let m = c.new_member(p);
            c.band.push(m);
        }
        if let Some(r) = c.band.first_mut() {
            r.health = 50;
            r.state = rhviewer::campaign::MemberState::Wounded;
        }
    }
    let mut flow = in_sherwood(c);
    flow.open_map();
    if ui != "map" {
        let skill_mission = flow.campaign.as_ref().and_then(|c| {
            c.offer.iter().copied().find(|&i| !c.missions[i].required_skills.is_empty())
        });
        if let Some(i) = skill_mission.or(flow.map_pick) {
        flow.map_select(i);
        flow.map_confirm(true);
        }
    }
    let mut s = Session::load(args, gd, bank, creator, sys, rhviewer::campaign::HQ_FILE, args.size, settings, Some(&flow))?;
    s.advance(args.time, args.size);
    s.sync_hud(sys);
    let dbg = Debug::default();
    let mut painter = Ui { canvas, tex, sys };
    s.draw(&mut painter, &dbg, false, 0)?;
    let c = flow.campaign.as_ref().context("campaign")?;
    if ui == "map" {
        campaign_map::draw_campaign_map(&mut painter, c, flow.map_pick, true, Some(true), mouse, 0)?;
    } else {
        campaign_map::draw_team_select(&mut painter, c, flow.notice.as_deref(), mouse, 0)?;
    }
    draw_cursor(&mut painter, mouse, 0)?;
    save_png(canvas, out)
}

fn camp_screenshot<'tc>(args: &Args, gd: &Gd, bank: &'tc SpriteBank, out: &Path, ctx: ShotCtx<'_, 'tc>, settings: &MenuSettings) -> Result<()> {
    let (canvas, creator, sys, tex) = ctx;
    let mut c = load_campaign(gd, Some(1)).context("campaign")?;
    c.reset(1);
    for id in ["SA", "SB", "SC"] {
        c.complete(id);
    }
    c.band_from_history();
    for p in [7, 8, 9, 7] {
        let m = c.new_member(p);
        c.band.push(m);
    }
    c.current = Some("HQ".into());
    let flow = in_sherwood(c);
    let mut s = Session::load(args, gd, bank, creator, sys, rhviewer::campaign::HQ_FILE, args.size, settings, Some(&flow))?;
    if let Some(rt) = s.script.as_mut() {
        rt.popup_auto_close = Some(5);
    }
    s.advance(args.time.max(2.0), args.size);
    let zone = s.script.as_ref().and_then(|rt| {
        let &(loc, _, _) = rt.host.production.get(&(rhviewer::campaign::ProductionKind::Combat as i32))?;
        rt.host.world.locations.get(rhviewer::script::world::unhandle(loc, rhviewer::script::world::tag::LOCATION)?).map(|l| l.pos)
    });
    let at = zone.context("combat-training zone")?;
    s.cam = rhviewer::render::Camera::centered_on(at, args.size, 1.0);
    let mouse = (args.size.0 as f32 / 2.0, args.size.1 as f32 / 2.0);
    s.hud.ui_scale = s.ui_scale;
    s.hud.mouse_pos = ui_point(mouse, s.ui_scale);
    s.sync_hud(sys);
    let dbg = Debug::default();
    let mut painter = Ui { canvas, tex, sys };
    s.draw(&mut painter, &dbg, true, 0)?;
    draw_cursor(&mut painter, mouse, 0)?;
    save_png(canvas, out)
}

/// A campaign playing in Sherwood.
fn in_sherwood(c: Campaign) -> GameFlow {
    let mut flow = GameFlow::new(Some(c));
    flow.mission = Some(rhviewer::campaign::HQ_FILE.to_string());
    flow.in_campaign = true;
    flow.state = State::Playing;
    flow
}

fn save_png(canvas: &Canvas<Surface<'static>>, out: &Path) -> Result<()> {
    let (w, h, _) = save_canvas_png(canvas, out)?;
    eprintln!("wrote {} ({w}x{h})", out.display());
    Ok(())
}

fn run_script(script: Option<&mut ScriptRuntime>, scene: &mut Scene, tick: u64) {
    let Some(rt) = script else { return };
    while rt.tick <= tick {
        rt.tick(scene);
        for ev in rt.take_ui_events() {
            eprintln!("script @{:.2}s: {ev:?}", rt.tick as f64 * TICK_SECONDS);
        }
        for e in rt.errors.drain(..) {
            eprintln!("script error: {e}");
        }
    }
}

fn screenshot(args: &Args, gd: &Gd, scene: &mut Scene, mut script: Option<ScriptRuntime>, bank: &SpriteBank, out: &PathBuf) -> Result<()> {
    let tick = (args.time / TICK_SECONDS) as u64;
    if let Some(rt) = script.as_mut() {
        rt.popup_auto_close = Some(50);
    }
    let mut ordered = Vec::new();
    if let Some(target) = args.order {
        let heroes = scene.heroes();
        let who = *heroes.get(args.hero).with_context(|| format!("--hero {}: only {} heroes", args.hero, heroes.len()))?;
        ordered.push(who);
        let n = scene.order_move(&[who], target, args.run);
        let m = scene.sprites[who].motion.as_deref().unwrap();
        eprintln!(
            "order: {} -> {target:?}: {}",
            scene.sprites[who].label,
            if n == 0 {
                "no path".to_string()
            } else {
                let mut layers: Vec<u16> = m.path.iter().map(|p| p.layer).collect();
                layers.dedup();
                format!("{} points, {:.0} px, layers {layers:?}", m.path.len(), rhviewer::nav::path_length(&m.path))
            }
        );
    }
    if std::env::var_os("RH_PATH_DEBUG").is_some() {
        for &i in &ordered {
            for p in &scene.sprites[i].motion.as_deref().unwrap().path {
                let link = p.link.and_then(|l| scene.nav.as_ref().map(|n| n.links[l].kind));
                eprintln!("  {:?} area {} layer {} {link:?}", p.pos, p.area, p.layer);
            }
        }
    }
    let planned: Vec<Vec<(f32, f32)>> =
        ordered.iter().filter_map(|&i| scene.sprites[i].motion.as_deref()).map(|m| m.remaining_path()).collect();
    for t in 1..=tick {
        scene.step(t);
    }
    if let Some(&i) = ordered.first() {
        let m = scene.sprites[i].motion.as_deref().unwrap();
        eprintln!("after {tick} ticks: at {:?} layer {} anim {} dir {}", m.feet(), m.layer, m.anim, m.dir);
    }
    run_script(script.as_mut(), scene, tick);
    let script_focus = script.as_ref().and_then(|rt| rt.camera_focus());
    let scene = &*scene;
    let map = (scene.backdrop.width, scene.backdrop.height);
    let (size, cam) = if args.full {
        let size = ((map.0 as f32 * args.zoom) as u32, (map.1 as f32 * args.zoom) as u32);
        (size, Camera { x: 0.0, y: 0.0, zoom: args.zoom })
    } else {
        let focus = args.at.or(script_focus).unwrap_or_else(|| {
            let f = scene.default_focus();
            (f.0 as f32, f.1 as f32)
        });
        let mut cam = Camera::centered_on(focus, args.size, args.zoom);
        if args.at.is_none() {
            cam.clamp(map, args.size);
        }
        (args.size, cam)
    };
    let surface = Surface::new(size.0, size.1, PixelFormat::RGBA32)?;
    let mut canvas = Canvas::from_surface(surface)?;
    let creator = canvas.texture_creator();
    let palette = if args.colorblind { ColorPalette::ColorBlind } else { ColorPalette::Standard };
    let mut renderer = SceneRenderer::new(&creator, bank, scene)?;
    renderer.set_hd_characters(args.hd_characters, None);
    renderer.color_palette = palette;
    renderer.draw(
        &mut canvas,
        scene,
        &cam,
        tick,
        DrawOptions { overlay: args.overlay, labels: false, color_palette: palette, ..Default::default() },
    )?;
    if args.order.is_some() || args.overlay || args.graph {
        let sel = Selection { heroes: ordered, ..Default::default() };
        draw_orders(&mut canvas, scene, &cam, &sel, args.overlay || args.order.is_some(), args.graph, &planned, None, palette)?;
    }
    if let Some(id) = script.as_ref().and_then(|rt| rt.popup())
        && let Some(text) = load_text(gd, scene)
    {
        Ui { canvas: &mut canvas, tex: &mut UiTextures::new(&creator), sys: &text }.popup(&script_popup(id), 0)?;
    }
    let (w, h, _) = save_canvas_png(&canvas, out)?;
    let c = cam.center(size);
    eprintln!(
        "wrote {} ({w}x{h}, centre {:.0},{:.0}, zoom {}, {} frames decoded)",
        out.display(),
        c.0,
        c.1,
        cam.zoom,
        renderer.cached_frames()
    );
    Ok(())
}

/// `ev` with its pointer coordinates divided by the UI `scale` (`UiTextures::with_ui_scale`).
fn scale_event(ev: &Event, scale: f32) -> Event {
    let mut e = ev.clone();
    if (scale - 1.0).abs() < 0.01 || scale <= 0.0 {
        return e;
    }
    match &mut e {
        Event::MouseMotion { x, y, xrel, yrel, .. } => {
            *x /= scale;
            *y /= scale;
            *xrel /= scale;
            *yrel /= scale;
        }
        Event::MouseButtonDown { x, y, .. } | Event::MouseButtonUp { x, y, .. } => {
            *x /= scale;
            *y /= scale;
        }
        Event::MouseWheel { mouse_x, mouse_y, .. } => {
            *mouse_x /= scale;
            *mouse_y /= scale;
        }
        _ => {}
    }
    e
}

/// Gameplay zoom range `(min, max)` for a `map`-sized level in a `view`-sized window **[eng]**:
/// out to [`MIN_ZOOM`] with `wide` (the default) or [`CLASSIC_MIN_ZOOM`], but in wide mode never
/// further out than the zoom at which the whole level fills [`LEVEL_FIT_SHARE`] of the window
/// (a border all around it; more would only add black), and never above 1 for that fit limit.
/// Zooming out over a level smaller than the window centres it ([`recentre_small_level`]).
fn zoom_range(map: (u32, u32), view: (u32, u32), wide: bool) -> (f32, f32) {
    if !wide {
        return (CLASSIC_MIN_ZOOM, MAX_ZOOM);
    }
    let fit = if map.0 == 0 || map.1 == 0 {
        MIN_ZOOM
    } else {
        (view.0 as f32 / map.0 as f32).min(view.1 as f32 / map.1 as f32) * LEVEL_FIT_SHARE
    };
    (MIN_ZOOM.max(fit.min(1.0)), MAX_ZOOM)
}

/// While zooming out, ease each axis on which the level has become smaller than the window toward
/// the centred position, by the zoom's own easing fraction `k` (0..=1) **[eng]**: the wheel zooms
/// about the cursor, which would otherwise leave a small level stuck against one side of the
/// window. Panning afterwards still has the [`Camera::clamp`] overscroll.
fn recentre_small_level(cam: &mut Camera, map: (u32, u32), view: (u32, u32), k: f32) {
    let k = k.clamp(0.0, 1.0);
    let (vw, vh) = (view.0 as f32 / cam.zoom, view.1 as f32 / cam.zoom);
    if (map.0 as f32) < vw {
        cam.x += ((map.0 as f32 - vw) / 2.0 - cam.x) * k;
    }
    if (map.1 as f32) < vh {
        cam.y += ((map.1 as f32 - vh) / 2.0 - cam.y) * k;
    }
}

fn set_zoom(cam: &mut Camera, view: (u32, u32), anchor: Option<(f32, f32)>, zoom: f32) {
    let (ax, ay) = anchor.unwrap_or((view.0 as f32 / 2.0, view.1 as f32 / 2.0));
    let (mx, my) = (cam.x + ax / cam.zoom, cam.y + ay / cam.zoom);
    cam.zoom = zoom;
    cam.x = mx - ax / cam.zoom;
    cam.y = my - ay / cam.zoom;
}

#[cfg(test)]
mod tests {
    mod clicks;
    use super::*;

    #[test]
    fn camera_zoom_stays_within_the_gameplay_range() {
        let big = (6000, 4000);
        assert_eq!(zoom_range(big, (1280, 720), true), (MIN_ZOOM, MAX_ZOOM));
        assert_eq!(zoom_range(big, (1280, 720), false), (CLASSIC_MIN_ZOOM, MAX_ZOOM));
        let (lo, _) = zoom_range((2560, 1440), (1280, 720), true);
        assert!((lo - 0.5 * LEVEL_FIT_SHARE).abs() < 1e-6, "{lo}");
        let (lo, _) = zoom_range((2240, 1250), (1920, 1080), true);
        assert!(lo < 0.7 && lo > MIN_ZOOM, "{lo}");
        assert_eq!(zoom_range((400, 300), (1920, 1080), true).0, 1.0);
        assert!(MIN_ZOOM <= DEFAULT_ZOOM && DEFAULT_ZOOM < 1.0);
    }

    /// R44: zooming out past the point where the level fits centres it on that axis; an axis
    /// still bigger than the window keeps the wheel's anchor.
    #[test]
    fn zooming_out_centres_a_level_smaller_than_the_window() {
        let map = (2000, 1000);
        let view = (1920, 1080);
        let mut cam = Camera { x: -300.0, y: 100.0, zoom: 0.5 };
        recentre_small_level(&mut cam, map, view, 1.0);
        assert!((cam.x - (2000.0 - 3840.0) / 2.0).abs() < 1e-3, "{}", cam.x);
        assert!((cam.y - (1000.0 - 2160.0) / 2.0).abs() < 1e-3, "{}", cam.y);
        let mut cam = Camera { x: 123.0, y: 0.0, zoom: 1.5 };
        recentre_small_level(&mut cam, map, view, 0.5);
        assert_eq!(cam.x, 123.0);
        assert_eq!(cam.y, 0.0);
    }

    #[test]
    fn offscreen_arrows_sit_on_the_inset_edge_toward_the_hero() {
        let view = (1280.0, 640.0);
        let c = (640.0, 320.0);
        let (tip, dir) = edge_arrow((5000.0, 320.0), c, view, 16.0).unwrap();
        assert!((tip.0 - 1264.0).abs() < 1e-3 && (tip.1 - 320.0).abs() < 1e-3, "{tip:?}");
        assert!((dir.0 - 1.0).abs() < 1e-6);
        let (tip, _) = edge_arrow((-3000.0, -3000.0), c, view, 16.0).unwrap();
        assert!((tip.1 - 16.0).abs() < 1e-3 && tip.0 > 16.0, "{tip:?}");
        assert!(edge_arrow(c, c, view, 16.0).is_none());
    }

    #[test]
    fn set_zoom_keeps_the_anchor_point_fixed() {
        let mut cam = Camera { x: 100.0, y: 50.0, zoom: 1.0 };
        let anchor = (300.0, 200.0);
        let before = (cam.x + anchor.0 / cam.zoom, cam.y + anchor.1 / cam.zoom);
        for z in [0.6, 0.4, 1.7, 2.0] {
            set_zoom(&mut cam, (1280, 720), Some(anchor), z);
            let after = (cam.x + anchor.0 / cam.zoom, cam.y + anchor.1 / cam.zoom);
            assert!((after.0 - before.0).abs() < 1e-3 && (after.1 - before.1).abs() < 1e-3, "zoom {z}");
        }
    }

    #[test]
    fn story_popup_freezes_scene_and_script_ticks() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "H01_Lin_VL");
        s.script
            .as_mut()
            .unwrap()
            .host
            .open_popup(UiEvent::Popup { text: 0 });

        let (time, sim_tick, script_tick, positions) = (
            s.time,
            s.sim_tick,
            s.script.as_ref().unwrap().tick,
            s.scene.sprites.iter().map(|sp| sp.pos).collect::<Vec<_>>(),
        );
        s.advance(1.0, (1280, 720));
        assert_eq!(s.time, time);
        assert_eq!(s.sim_tick, sim_tick);
        assert_eq!(s.script.as_ref().unwrap().tick, script_tick);
        assert_eq!(s.scene.sprites.iter().map(|sp| sp.pos).collect::<Vec<_>>(), positions);
        s.script.as_mut().unwrap().close_popup();

        let bindings = InputBindings::from_config(rhviewer::input::KeyConfig::fallback(rhviewer::ui::KeySet::Default1));
        let mut dbg = Debug::default();
        for (code, scancode) in [
            (Keycode::Return, Scancode::Return),
            (Keycode::Space, Scancode::Space),
            (Keycode::Escape, Scancode::Escape),
        ] {
            s.script.as_mut().unwrap().host.open_popup(UiEvent::Popup { text: 0 });
            let event = key(scancode, code);
            assert_eq!(s.input(&event, &sys, &mut dbg, &bindings), None);
            assert!(!s.popup_open());
        }

        s.script.as_mut().unwrap().host.open_popup(UiEvent::Popup { text: 0 });
        let selected = s.sel.heroes.clone();
        let [down, up] = click(MouseButton::Left, (0.0, 0.0));
        assert_eq!(s.input(&down, &sys, &mut dbg, &bindings), None);
        assert_eq!(s.input(&up, &sys, &mut dbg, &bindings), None);
        assert!(!s.popup_open());
        assert_eq!(s.sel.heroes, selected);
    }

    /// A message scroll is drawn over the HUD: the objectives panel and the minimap, both on by
    /// default, leave its pixels alone on a small view.
    #[test]
    fn message_scroll_covers_the_hud() {
        let Some((mut game, mut sys)) = TestGame::new() else { return };
        let mut s = Session::load(
            &test_args(), &game.gd, &game.bank, &game.creator, &mut sys, "H01_Lin_VL", (800, 450), &MenuSettings::default(), None,
        )
        .unwrap();
        s.script.as_mut().unwrap().host.open_popup(UiEvent::Popup { text: 0 });
        let mut tex = UiTextures::new(&game.creator);
        s.hud.mouse_pos = (0.0, 440.0);
        let mut shots = Vec::new();
        for objectives in [true, false] {
            s.hud.show_objectives = objectives;
            let canvas = &mut game._canvas;
            canvas.set_draw_color(sdl3::pixels::Color::RGB(0, 0, 0));
            canvas.clear();
            let mut ui = Ui { canvas, tex: &mut tex, sys: &sys };
            let mut rect = None;
            ui.scaled(1.6, |ui| {
                rect = ui.popup(&script_popup(s.script.as_ref().unwrap().popup().unwrap()), 0)?;
                ui.canvas.set_draw_color(sdl3::pixels::Color::RGBA(0, 0, 0, 0));
                ui.canvas.clear();
                s.draw_ui(ui, 0)
            })
            .unwrap();
            let r = rect.expect("popup text");
            // The text area: the torn edges of the parchment are see-through.
            let area = sdl3::rect::Rect::new((r.x + 42) * 8 / 5, (r.y + 42) * 8 / 5, (r.w - 84) as u32 * 8 / 5, (r.h - 84) as u32 * 8 / 5);
            let px = ui.canvas.read_pixels(Some(area)).unwrap().convert_format(PixelFormat::RGBA32).unwrap();
            shots.push(px.with_lock(<[u8]>::to_vec));
        }
        assert!(!s.hud.objectives.is_empty());
        assert!(shots[0] == shots[1], "the objectives panel is drawn over the message");
    }

    type TestSession<'a> = Session<'a, sdl3::surface::SurfaceContext<'static>>;

    struct TestGame {
        creator: TextureCreator<sdl3::surface::SurfaceContext<'static>>,
        _canvas: Canvas<Surface<'static>>,
        bank: std::sync::Arc<SpriteBank>,
        gd: Gd,
    }

    impl TestGame {
        fn new() -> Option<(Self, TextSystem)> {
            static TEXT_SYS: std::sync::OnceLock<TextSystem> = std::sync::OnceLock::new();
            let gd = rhviewer::gamedata::test_game_data()?;
            let bank = SpriteBank::open_game_shared(&gd).unwrap();
            let sys = TEXT_SYS.get_or_init(|| TextSystem::load(&gd).unwrap()).clone();
            let surface = Surface::new(1280, 720, PixelFormat::RGBA32).unwrap();
            let canvas = Canvas::from_surface(surface).unwrap();
            let creator = canvas.texture_creator();
            Some((Self { gd, bank, creator, _canvas: canvas }, sys))
        }

        fn mission(&self, sys: &mut TextSystem, name: &str) -> TestSession<'_> {
            self.load(sys, name, &MenuSettings::default(), None)
        }

        fn load(
            &self,
            sys: &mut TextSystem,
            name: &str,
            settings: &MenuSettings,
            flow: Option<&GameFlow>,
        ) -> TestSession<'_> {
            Session::load(
                &test_args(), &self.gd, &self.bank, &self.creator, sys, name, (1280, 720), settings, flow,
            ).unwrap()
        }
    }

    impl<C> Session<'_, C> {
        fn input(&mut self, ev: &Event, sys: &TextSystem, dbg: &mut Debug, bindings: &InputBindings) -> Option<UiAction> {
            self.handle_event(ev, sys, dbg, Mod::empty(), 0, (1280, 720), bindings)
        }

        /// The events with the WASD keys and no debug keys.
        fn send<'e>(&mut self, sys: &TextSystem, events: impl IntoIterator<Item = &'e Event>) {
            for ev in events {
                self.input(ev, sys, &mut Debug::default(), &InputBindings::wasd());
            }
        }
    }

    fn test_args() -> Args {
        Args {
            mission: Some("H01_Lin_VL".into()),
            data: "../game".into(),
            zoom: 1.0,
            skip_briefing: true,
            no_cinematics: true,
            size: (1280, 720),
            ..Default::default()
        }
    }

    fn key(sc: Scancode, k: Keycode) -> Event {
        Event::KeyDown { timestamp: 0, window_id: 0, keycode: Some(k), scancode: Some(sc), keymod: Mod::empty(), repeat: false, which: 0, raw: 0 }
    }

    fn key_up(sc: Scancode, k: Keycode) -> Event {
        Event::KeyUp { timestamp: 0, window_id: 0, keycode: Some(k), scancode: Some(sc), keymod: Mod::empty(), repeat: false, which: 0, raw: 0 }
    }

    fn motion(x: f32, y: f32) -> Event {
        let mousestate = sdl3::mouse::MouseState::from_sdl_state(0);
        Event::MouseMotion { timestamp: 0, window_id: 0, which: 0, mousestate, x, y, xrel: 0.0, yrel: 0.0 }
    }

    #[test]
    fn middle_drag_pans() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "H01_Lin_VL");
        play(&mut s, 1.0);
        let (bindings, mut dbg) = (InputBindings::wasd(), Debug::default());
        let mut drag = motion(600.0, 300.0);
        if let Event::MouseMotion { xrel, yrel, .. } = &mut drag {
            (*xrel, *yrel) = (-30.0, 12.0);
        }
        let [down, up] = click(MouseButton::Middle, (630.0, 288.0));
        let (x, y, z) = (s.cam.x, s.cam.y, s.cam.zoom);
        for ev in [&drag, &down, &drag, &up, &drag] {
            s.input(ev, &sys, &mut dbg, &bindings);
        }
        assert!((s.cam.x - x - 30.0 / z).abs() < 0.01 && (s.cam.y - y + 12.0 / z).abs() < 0.01);
    }

    fn click(btn: MouseButton, (x, y): (f32, f32)) -> [Event; 2] {
        [
            Event::MouseButtonDown { timestamp: 0, window_id: 0, which: 0, mouse_btn: btn, clicks: 1, x, y },
            Event::MouseButtonUp { timestamp: 1, window_id: 0, which: 0, mouse_btn: btn, clicks: 1, x, y },
        ]
    }

    /// Run `secs` of play, dismissing story popups.
    fn play<C>(s: &mut Session<'_, C>, secs: f64) {
        for _ in 0..(secs * 25.0) as usize {
            if let Some(rt) = s.script.as_mut() {
                rt.close_popup();
            }
            s.advance(TICK_SECONDS, (1280, 720));
        }
    }

    /// H01 with Robin selected, the camera on the nearest enemy he may shoot, and the screen point
    /// over that enemy.
    fn shooting_session<'a>(
        game: &'a TestGame,
        sys: &mut TextSystem,
    ) -> (TestSession<'a>, usize, usize, (f32, f32)) {
        let mut s = game.mission(sys, "H01_Lin_VL");
        play(&mut s, 1.0);
        let robin = *s.scene.actions.heroes.keys().find(|&&h| s.scene.sprites[h].label.starts_with("RobinHood")).unwrap();
        s.sel.heroes = vec![robin];
        let tick = s.tick();
        let mut targets: Vec<usize> = s
            .scene
            .actions
            .npcs
            .keys()
            .copied()
            .filter(|&v| !s.scene.sprites[v].hidden && s.scene.can_order(robin, Order::Shoot, v).is_ok())
            .collect();
        targets.sort_by_key(|&v| rhviewer::actions::ground_dist(s.scene.feet_of(robin), s.scene.feet_of(v)) as i64);
        for v in targets {
            let f = s.scene.feet_of(v);
            for dy in [20.0, 30.0, 40.0, 10.0] {
                let p = (f.0, f.1 - dy);
                if game::pick_npc(&s.scene, p, tick) == Some(v) {
                    s.cam.zoom = 1.0;
                    s.cam.x = p.0 - 640.0;
                    s.cam.y = p.1 - 360.0;
                    return (s, robin, v, (640.0, 360.0));
                }
            }
        }
        panic!("no enemy Robin can shoot in H01");
    }

    fn assert_shot<C>(s: &mut Session<'_, C>, robin: usize, v: usize) {
        let hp0 = s.scene.actions.npcs[&v].health;
        play(s, 20.0);
        assert!(s.scene.actions.heroes[&robin].arrows() < 12, "Robin never shot");
        assert!(s.scene.actions.npcs[&v].health < hp0 || s.scene.npc_state(v) == Some(rhviewer::actions::NpcState::Dead), "the arrow missed");
    }

    #[test]
    fn right_click_fires_an_armed_bow() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let (mut s, robin, v, at) = shooting_session(&game, &mut sys);
        let g = key(Scancode::G, Keycode::G);
        s.send(&sys, [&g]);
        s.send(&sys, [&g]);
        assert_eq!(s.armed, None);
        s.send(&sys, [&g]);
        assert_eq!(s.armed, Some(Order::Shoot));
        let tick = s.tick();
        let p = s.to_map(at.0, at.1);
        assert_eq!(game::context_cursor(&s.scene, &s.hud, &s.sel.heroes, s.armed, p, tick), rhviewer::ui::CursorKind::Target);
        s.send(&sys, &click(MouseButton::Right, at));
        assert_eq!(s.armed, None);
        assert_shot(&mut s, robin, v);
    }

    /// HUD events 0x16 / 0x17 around Stuteley's disguise (`0x49aa07`, `0x546367`, `0x4dc0d1`,
    /// `FUN_004dce20`): the slot shows armed while he begs and he is left selected alone; pressing
    /// the right button on the slot gets him up; selecting a second hero cancels the mode (247) too.
    #[test]
    fn disguise_keeps_its_slot_armed_and_a_group_selection_ends_it() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "H02_Not_EC");
        play(&mut s, 1.0);
        s.scene.ai.enabled = false;
        let named = |s: &TestSession<'_>, n: &str| {
            *s.scene.actions.heroes.keys().find(|&&h| s.scene.sprites[h].label.starts_with(n)).unwrap()
        };
        let (stut, robin) = (named(&s, "Stuteley"), named(&s, "RobinHood"));
        let k = (0..3).find(|&k| s.scene.slot_order(stut, k) == Some(Order::Disguise)).unwrap();
        let disguise = |s: &mut TestSession<'_>, sys: &TextSystem| {
            s.scene.order_action(stut, Order::Disguise, stut).expect("disguise");
            play(s, 1.0);
            s.sync_hud(sys);
            assert!(s.scene.is_disguised(stut));
        };
        s.sel.heroes = vec![robin, stut];
        s.sync_hud(&sys);
        disguise(&mut s, &sys);
        assert_eq!(s.sel.heroes, vec![stut]);
        assert_eq!(s.armed, None);
        assert!(s.hud.action_slots.iter().any(|x| x.hero == stut && x.slot == k && x.armed));
        let r = s.hud.hero_slot_rect(stut, k).unwrap();
        let at = ((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32);
        s.send(&sys, &click(MouseButton::Left, at));
        s.arm_slot(k);
        assert!(s.scene.is_disguised(stut));
        s.send(&sys, &click(MouseButton::Right, at));
        assert_eq!(s.armed, None);
        assert_eq!(s.scene.sprites[stut].anim, rhviewer::actions::disguise::anims::DISGUISE_OFF);
        play(&mut s, 1.0);
        s.sync_hud(&sys);
        assert_eq!(s.scene.item_stance(stut), None);
        assert!(!s.hud.action_slots.iter().any(|x| x.hero == stut && x.slot == k && x.armed));
        disguise(&mut s, &sys);
        s.sel.heroes.push(robin);
        s.sync_hud(&sys);
        assert_eq!(s.scene.sprites[stut].anim, rhviewer::actions::disguise::anims::DISGUISE_OFF);
    }

    #[test]
    fn a_cutscene_zooms_and_gives_the_players_zoom_back() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let (mut s, ..) = shooting_session(&game, &mut sys);
        let view = (640, 480);
        s.zoom_goal = None;
        s.cam.zoom = 0.8;
        for (locked, zoom, shown) in [(false, 2.0, 0.8), (true, 2.0, 2.0), (true, 1.0, 1.0), (false, 1.0, 0.8)] {
            let host = &mut s.script.as_mut().unwrap().host;
            host.user_locked = locked;
            host.set_zoom(zoom);
            s.follow_script_zoom(view);
            s.step_zoom(view, 10.0);
            assert_eq!(s.cam.zoom, shown, "locked {locked}, script {zoom}");
        }
    }

    #[test]
    fn selecting_a_portrait_again_centres_the_camera() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let (mut s, robin, _, _) = shooting_session(&game, &mut sys);
        let view = (1024, 768);
        s.sel.heroes.clear();
        let focus = game::camera_on(&s.scene, view, s.cam.zoom, s.scene.feet_of(robin));
        s.cam.x = focus.x + 100.0;
        let select = UiAction::SelectHero(robin);
        s.apply_hud(&select, view, false);
        assert_eq!(s.sel.heroes, [robin]);
        assert_eq!(s.cam.x, focus.x + 100.0);
        s.apply_hud(&select, view, false);
        assert_eq!((s.cam.x, s.cam.y), (focus.x, focus.y));
    }

    /// An armed action belongs to one hero: his portrait or anybody else's puts it away, and arming one selects him.
    #[test]
    fn an_armed_action_goes_with_its_hero() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "H02_Not_EC");
        play(&mut s, 0.5);
        let view = (1024, 768);
        let archer = |s: &TestSession, h: usize| (0..3).find(|&k| s.scene.slot_order(h, k) == Some(Order::Shoot));
        let heroes = s.scene.heroes();
        let (a, slot) = heroes.iter().find_map(|&h| Some((h, archer(&s, h)?))).unwrap();
        let b = *heroes.iter().find(|&&h| h != a).unwrap();
        let arm = UiAction::ArmHeroSlot(a, slot);

        s.sel.heroes = vec![b];
        s.apply_hud(&arm, view, false);
        assert_eq!((&s.sel.heroes[..], s.armed), (&[a][..], Some(Order::Shoot)));
        let cam = (s.cam.x, s.cam.y);
        s.apply_hud(&UiAction::SelectHero(a), view, false);
        assert_eq!((&s.sel.heroes[..], s.armed), (&[a][..], None));
        assert_eq!((s.cam.x, s.cam.y), cam);

        s.apply_hud(&arm, view, false);
        s.apply_hud(&UiAction::SelectHero(b), view, false);
        s.apply_hud(&UiAction::SelectHero(a), view, false);
        assert_eq!((&s.sel.heroes[..], s.armed), (&[a][..], None));

        // In a group he takes the lead and the others stay.
        s.sel.heroes = vec![b, a];
        s.apply_hud(&arm, view, false);
        assert_eq!((&s.sel.heroes[..], s.armed), (&[a, b][..], Some(Order::Shoot)));
    }

    #[test]
    fn clicking_the_bow_slot_button_arms_the_bow() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let (mut s, robin, v, at) = shooting_session(&game, &mut sys);
        s.sync_hud(&sys);
        let k = (0..3).find(|&k| s.scene.slot_order(robin, k) == Some(Order::Shoot)).unwrap();
        let slot = s.hud.action_slots.iter().find(|x| x.slot == k).copied().expect("bow slot shown");
        assert_eq!((slot.item, slot.count, slot.armed), (1, Some((12, 12)), false));
        let r = s.hud.action_slot_rect(k).unwrap();
        let button = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0);
        for _ in 0..2 {
            s.send(&sys, &click(MouseButton::Left, button));
        }
        assert_eq!(s.armed, None);
        s.send(&sys, &click(MouseButton::Left, button));
        assert_eq!(s.armed, Some(Order::Shoot));
        s.sync_hud(&sys);
        assert!(s.hud.action_slots.iter().any(|x| x.slot == k && x.armed));
        s.send(&sys, &click(MouseButton::Left, at));
        assert_eq!(s.armed, None);
        assert_shot(&mut s, robin, v);
    }

    #[test]
    fn session_syncs_selection_and_armed_to_script_host() {
        use rhviewer::script::world::{handle, tag};
        use rhvm::{ArgKind, NativeArg, NativeHost};

        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "S05_Yrk_EC");
        play(&mut s, 0.5);

        let pc0 = s.script.as_ref().unwrap().host.world.pcs[0];
        let pc1 = s.script.as_ref().unwrap().host.world.pcs[1];
        let sp0 = s.script.as_ref().unwrap().host.world.entities[pc0].sprite.unwrap();
        let sp1 = s.script.as_ref().unwrap().host.world.entities[pc1].sprite.unwrap();

        s.sel.heroes = vec![sp1];
        s.advance(TICK_SECONDS, (1280, 720));
        let host = &mut s.script.as_mut().unwrap().host;
        assert!(!host.call(248, &[NativeArg::Handle(ArgKind::Pc, handle(tag::ACTOR, pc0))]).unwrap().as_bool());
        assert!(host.call(248, &[NativeArg::Handle(ArgKind::Pc, handle(tag::ACTOR, pc1))]).unwrap().as_bool());
        assert_eq!(host.call(249, &[]).unwrap().as_i32(), 1);
        assert_eq!(host.call(250, &[NativeArg::Int(0)]).unwrap().as_u32(), handle(tag::ACTOR, pc1));

        s.sel.heroes = vec![sp0];
        s.script.as_mut().unwrap().host.user_locked = false;
        s.send(&sys, [&key(Scancode::G, Keycode::G)]);
        assert_eq!(s.armed, Some(Order::Shoot));
        s.advance(TICK_SECONDS, (1280, 720));
        let host = &mut s.script.as_mut().unwrap().host;
        assert!(host.call(258, &[NativeArg::Handle(ArgKind::Pc, handle(tag::ACTOR, pc0))]).unwrap().as_bool());
        assert!(!host.call(258, &[NativeArg::Handle(ArgKind::Pc, handle(tag::ACTOR, pc1))]).unwrap().as_bool());
    }

    #[test]
    fn go_behind_house_right_click_targets_lower_layer() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "Sherwood");
        play(&mut s, 0.5);
        let h = s
            .scene
            .heroes()
            .into_iter()
            .find(|&h| s.scene.sprites[h].motion.as_deref().is_some_and(|m| m.layer == 0))
            .expect("grounded hero in Sherwood");
        s.sel.heroes = vec![h];
        let tick = s.tick();
        // Find a clear overlapping point on the Sherwood treehouse (layer 4 over ground layer 0)
        // away from any scroll/bonus/character/door so the right-click reaches the ground handler.
        let p = {
            let nav = s.scene.nav.as_ref().unwrap();
            (680..920)
                .step_by(6)
                .flat_map(|x| (200..380).step_by(6).map(move |y| (x as f32, y as f32)))
                .find(|&q| {
                    let Some(top) = nav.locate(q, None) else { return false };
                    let Some(low) = nav.locate_below_top(q) else { return false };
                    nav.areas[top].layer == 4
                        && nav.areas[low].layer == 0
                        && s.scene.scroll_at_tick(q, tick).is_none()
                        && s.scene.bonus_at_tick(q, tick).is_none()
                        && s.scene.action_target_at(&[h], q, tick).is_none()
                        && game::pick_npc(&s.scene, q, tick).is_none()
                        && game::pick_hero(&s.scene, q, tick).is_none()
                        && matches!(game::movement_pick(&s.scene, &[h], q), game::MovePick::Ground)
                })
                .expect("unobstructed overlapping treehouse point in Sherwood")
        };
        s.cam = game::camera_on(&s.scene, (1280, 720), 1.0, p);
        let scr = ((p.0 - s.cam.x) * s.cam.zoom, (p.1 - s.cam.y) * s.cam.zoom);
        // Plain right-click picks the topmost layer (layer 4, `FUN_004e9760`).
        s.send(&sys, &click(MouseButton::Right, scr));
        assert_eq!(
            s.scene.sprites[h].motion.as_deref().and_then(|m| m.path.last()).map(|q| q.layer),
            Some(4)
        );
        // Holding slot 16 (`GoBehindHouse`, LShift in default bindings) skips layer 4 (`FUN_004e9920`)
        // and routes to layer 0 underneath.
        s.send(&sys, [&key(Scancode::LShift, Keycode::LShift)]);
        assert!(s.go_behind_house_held);
        s.send(&sys, &click(MouseButton::Right, scr));
        assert_eq!(
            s.scene.sprites[h].motion.as_deref().and_then(|m| m.path.last()).map(|q| q.layer),
            Some(0)
        );
        let key_up = Event::KeyUp {
            timestamp: 0,
            window_id: 0,
            keycode: Some(Keycode::LShift),
            scancode: Some(Scancode::LShift),
            keymod: Mod::empty(),
            repeat: false,
            which: 0,
            raw: 0,
        };
        s.send(&sys, [&key_up]);
        assert!(!s.go_behind_house_held);
    }

    #[test]
    fn a_script_lock_holds_the_mouse_and_the_keys() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "H01_Lin_VL");
        play(&mut s, 0.5);
        while s.popup_open() {
            s.send(&sys, [&key(Scancode::Return, Keycode::Return)]);
        }
        let h = s.scene.heroes()[0];
        for locked in [true, false] {
            s.script.as_mut().unwrap().host.user_locked = locked;
            s.sel.heroes = vec![h];
            let press = |s: &mut TestSession<'_>, sc, k| s.input(&key(sc, k), &sys, &mut Debug::default(), &InputBindings::wasd());
            assert!(matches!(press(&mut s, Scancode::F5, Keycode::F5), Some(UiAction::SaveSlot(_))));
            press(&mut s, Scancode::X, Keycode::X);
            assert_eq!(s.sel.heroes.is_empty(), !locked);
            if locked {
                assert!(matches!(press(&mut s, Scancode::Escape, Keycode::Escape), Some(UiAction::OpenPauseMenu)));
            }
            s.sel.heroes = vec![h];
            let feet = s.scene.feet_of(h);
            s.cam = game::camera_on(&s.scene, (1280, 720), 1.0, feet);
            let at = ((feet.0 + 40.0 - s.cam.x) * s.cam.zoom, (feet.1 - s.cam.y) * s.cam.zoom);
            s.send(&sys, &click(MouseButton::Right, at));
            assert_eq!(s.scene.sprites[h].motion.as_deref().unwrap().is_moving(), !locked);
        }
    }

    #[test]
    fn focus_loss_and_modal_input_drop_unfinished_gestures() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let view = (1280, 720);
        let mut s = game.mission(&mut sys, "H01_Lin_VL");
        let bindings = InputBindings::wasd();
        let mut dbg = Debug::default();
        s.dialog_press = Some(1);
        for modal in [false, true] {
            s.script.as_mut().unwrap().host.victory.prompt = modal;
            s.sel.press = Some((1.0, 2.0, 3.0, 4.0));
            s.sel.pan_from = Some((1.0, 2.0));
            s.sel.combat_drag = Some(CombatDrag { hero: 0, opens: None, points: vec![(1.0, 2.0)] });
            s.go_behind_house_held = true;
            s.clicks = ClickTracker::default();
            assert!(!s.clicks.click(0, 1.0, 2.0));
            let ev = if modal {
                key(Scancode::A, Keycode::A)
            } else {
                Event::Window { timestamp: 0, window_id: 0, win_event: sdl3::event::WindowEvent::FocusLost }
            };
            s.handle_event(&ev, &sys, &mut dbg, Mod::empty(), 0, view, &bindings);
            assert!(s.sel.press.is_none() && s.sel.pan_from.is_none() && s.sel.combat_drag.is_none());
            assert!(!s.go_behind_house_held && s.dialog_press.is_none());
            assert!(!s.clicks.click(10, 1.0, 2.0));
        }
    }

    #[test]
    fn drawn_cursor_follows_the_pointer_under_modal_popups() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "H01_Lin_VL");
        play(&mut s, 0.5);
        for scale in [1.0f32, 1.25, 1.5, 2.0] {
            s.ui_scale = scale;
            s.script.as_mut().unwrap().host.victory.prompt = true;
            assert!(s.popup_open());
            for (x, y) in [(100.0, 80.0), (900.0, 500.0)] {
                s.send(&sys, [&motion(x, y)]);
                assert_eq!(s.hud.mouse_pos, (x / scale, y / scale), "victory prompt, scale {scale}");
                s.sync_hud(&sys);
                assert_eq!(s.hud.cursor, rhviewer::ui::CursorKind::Default);
            }
            s.script.as_mut().unwrap().host.victory.prompt = false;
            s.dialog_popups.push_back(Popup { text_override: Some("test".into()), ..Popup::default() });
            s.send(&sys, [&motion(640.0, 360.0)]);
            assert_eq!(s.hud.mouse_pos, (640.0 / scale, 360.0 / scale), "dialogue, scale {scale}");
            s.dialog_popups.clear();
        }
    }

    #[test]
    fn session_consumes_dialog_boxes_and_map_displayed() {
        use rhvm::{NativeArg, NativeHost};

        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "H05_Lin_EC");
        play(&mut s, 0.5);

        // #17 ShowDialogBox(0) in H05 queues Godwin's liberation dialog (4 lines in RHLevelHE.red).
        s.script.as_mut().unwrap().host.call(17, &[NativeArg::Int(0)]).unwrap();
        s.sync_hud(&sys);
        assert!(s.script.as_ref().unwrap().host.dialog_boxes.is_empty());
        assert!(s.popup_open());
        assert_eq!(s.dialog_popups.len(), 4);
        assert_eq!(s.dialog_popups[0].speaker.as_deref(), Some("Robin"));
        assert_eq!(s.dialog_popups[1].speaker.as_deref(), Some("Godwin"));

        for _ in 0..4 {
            assert!(s.popup_open());
            s.send(&sys, [&key(Scancode::Return, Keycode::Return)]);
        }
        assert!(!s.popup_open());

        // #36 RecordDisplayMap consumes map_displayed and toggles HUD minimap.
        s.script.as_mut().unwrap().host.map_displayed = Some(0);
        s.advance(TICK_SECONDS, (1280, 720));
        assert!(!s.hud.show_minimap);
        assert_eq!(s.script.as_ref().unwrap().host.map_displayed, None);

        s.script.as_mut().unwrap().host.map_displayed = Some(1);
        s.advance(TICK_SECONDS, (1280, 720));
        assert!(s.hud.show_minimap);
        assert_eq!(s.script.as_ref().unwrap().host.map_displayed, None);
    }

    #[test]
    fn settings_sync_dialogue_volume_and_campaign_difficulty() {
        let Some(gd) = rhviewer::gamedata::test_game_data() else { return };
        let mut audio = Audio::new_offline(&gd).unwrap();
        let mut s = MenuSettings::default();
        s.dialogue_volume = 0.42;
        s.comments_volume = 0.37;
        s.comments_frequency = 7;
        s.difficulty = rhviewer::ui::Difficulty::Hard;
        apply_settings(&s, Some(&mut audio), &mut DrawOptions::default());
        assert!((audio.dialogue_volume() - 0.42).abs() < 1e-6);
        assert!((audio.comments_volume() - 0.37).abs() < 1e-6);
        assert_eq!(audio.comments_frequency(), 7);

        let mut flow = GameFlow::new(Campaign::load(&gd, 1).ok());
        sync_difficulty(&mut flow, rhviewer::ui::Difficulty::Easy);
        assert_eq!(flow.campaign.as_ref().unwrap().difficulty, 0);
        sync_difficulty(&mut flow, rhviewer::ui::Difficulty::Medium);
        assert_eq!(flow.campaign.as_ref().unwrap().difficulty, 1);
        sync_difficulty(&mut flow, rhviewer::ui::Difficulty::Hard);
        assert_eq!(flow.campaign.as_ref().unwrap().difficulty, 2);

        // Once a campaign is active, Options difficulty changes must not rewrite Campaign::difficulty.
        flow.in_campaign = true;
        sync_difficulty(&mut flow, rhviewer::ui::Difficulty::Easy);
        assert_eq!(flow.campaign.as_ref().unwrap().difficulty, 2);
    }

    #[test]
    fn dialogue_menu_end_skip_and_voice_end_advance() {
        use rhvm::{NativeArg, NativeHost};

        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "H05_Lin_EC");
        play(&mut s, 0.5);
        let mut audio = Audio::new_offline(&game.gd).unwrap();

        // Two ShowDialogBox calls: two dialogues of 4 lines each.
        let host = &mut s.script.as_mut().unwrap().host;
        host.call(17, &[NativeArg::Int(0)]).unwrap();
        host.call(17, &[NativeArg::Int(0)]).unwrap();
        s.sync_hud(&sys);
        assert_eq!(s.dialog_popups.len(), 8);
        assert!(s.dialogue_menu_open());

        s.flush_audio(&mut audio, &sys);
        s.send(&sys, [&key(Scancode::Escape, Keycode::Escape)]);
        assert_eq!(s.dialog_popups.len(), 4);
        assert_eq!(s.dialog_wavs.len(), 4);
        assert_eq!(s.dialog_groups.len(), 4);

        let b = rhviewer::ui::assets::RectI::new(392, 18, 496, 250);
        s.dialog_box = Some(b);
        let [skip, _] = dialogue_menu::button_rects(b);
        s.send(&sys, &click(MouseButton::Left, (b.x as f32 + 3.0, b.y as f32 + 3.0)));
        assert_eq!(s.dialog_popups.len(), 4);
        s.send(&sys, &click(MouseButton::Left, ((skip.x + 5) as f32, (skip.y + 5) as f32)));
        assert_eq!(s.dialog_popups.len(), 3);

        // The spoken line ending advances the menu by itself (`FUN_0052b530`).
        s.flush_audio(&mut audio, &sys);
        let vid = s.dialog_menu_voice.expect("line voice started");
        let mut mouths = std::collections::BTreeSet::new();
        for _ in 0..20 {
            let _ = audio.render_frames(1764);
            s.dialog_mouth.1 -= std::time::Duration::from_millis(40);
            s.flush_audio(&mut audio, &sys);
            mouths.insert(s.dialog_mouth.0.frame);
        }
        assert!(mouths.len() > 2, "{mouths:?}");
        let mut secs = 0;
        while audio.is_voice_playing(vid) && secs < 60 {
            let _ = audio.render_frames(44_100);
            secs += 1;
        }
        assert!(!audio.is_voice_playing(vid));
        s.dialog_mouth.0.step(1.0, false);
        s.dialog_mouth.1 = std::time::Instant::now();
        s.flush_audio(&mut audio, &sys);
        assert_eq!(s.dialog_mouth.0.frame, 0, "the next line starts with a closed mouth");
        assert_eq!(s.dialog_popups.len(), 2);
        assert!(s.dialog_menu_voice.is_some_and(|v| v != vid));
    }

    #[test]
    fn show_dialog_box_plays_spoken_wavs_through_dialogue_channel() {
        use rhvm::{NativeArg, NativeHost};

        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "H05_Lin_EC");
        play(&mut s, 0.5);
        let mut audio = Audio::new_offline(&game.gd).unwrap();

        s.script.as_mut().unwrap().host.call(17, &[NativeArg::Int(0)]).unwrap();
        s.sync_hud(&sys);
        assert_eq!(s.dialog_wavs.len(), 4);
        assert!(s.dialog_wavs[0].as_deref().is_some_and(|w| w.contains("DLG_HE_D00_S00")));

        s.flush_audio(&mut audio, &sys);
        let first_voice = s.dialog_voice.expect("line 0 spoken wav started");
        assert!(audio.is_voice_playing(first_voice));

        s.send(&sys, [&key(Scancode::Return, Keycode::Return)]);
        s.flush_audio(&mut audio, &sys);
        assert!(!audio.is_voice_playing(first_voice));
        let second_voice = s.dialog_voice.expect("line 1 spoken wav started");
        assert_ne!(first_voice, second_voice);
        assert!(audio.is_voice_playing(second_voice));
    }

    /// A merry man falls while another is at home: his portrait calls him, he walks in from the map edge 100 ticks
    /// later as a playable hero, and a save keeps him.
    #[test]
    fn a_fallen_merry_man_is_replaced_through_his_portrait() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut c = Campaign::load(&game.gd, 1).unwrap();
        let mission = "H05_Lin_EC";
        c.band = [0, 7, 8, 7].map(rhviewer::campaign::Member::new).to_vec();
        c.band[3].health = 60;
        c.team = vec![0, 1];
        c.current = Some(c.by_file(mission).unwrap().id.clone());
        let mut flow = GameFlow::new(Some(c));
        flow.in_campaign = true;
        flow.mission = Some(mission.to_string());
        let settings = MenuSettings::default();
        let mut sys2 = sys.clone();
        let mut s = game.load(&mut sys, mission, &settings, Some(&flow));
        play(&mut s, 0.5);
        assert!(!s.scene.mission.exits.is_empty());
        let dead = s.scene.heroes().into_iter().find(|&h| !s.scene.named_hero(h)).expect("a merry man");
        let step = |s: &mut Session<_>, flow: &mut GameFlow| {
            play(s, TICK_SECONDS);
            s.step_reinforcements(flow, &game.gd);
            s.sync_hud(&sys);
        };
        s.scene.actions.heroes.get_mut(&dead).unwrap().health = 0;
        step(&mut s, &mut flow);
        assert_eq!(s.scene.reinforce.offered, [dead]);
        let before = s.scene.heroes().len();
        s.apply_hud(&UiAction::CallReinforcement(dead), (1280, 720), false);
        assert_eq!(s.jingles, [jingle::REINFORCEMENT]);
        for _ in 0..98 {
            step(&mut s, &mut flow);
        }
        assert_eq!(s.scene.heroes().len(), before, "not before his time");
        for _ in 0..5 {
            step(&mut s, &mut flow);
        }
        let new = s.scene.reinforce.joined[0].sprite;
        assert_eq!(flow.campaign.as_ref().unwrap().team, [0, 1, 3], "the one of his profile");
        assert_eq!(s.scene.actions.heroes[&new].health, 60);
        assert!(!s.hud.heroes.iter().any(|h| h.sprite_idx == dead), "the dead man's portrait is gone");
        assert!(s.hud.heroes.iter().any(|h| h.sprite_idx == new));

        let hdr = SaveHeader {
            version: rhviewer::save::SAVE_VERSION,
            mission_name: s.scene.mission_name.clone(),
            mission_title: mission.to_string(),
            timestamp_secs: 0,
            sim_tick: s.sim_tick,
            in_campaign: false,
            difficulty: settings.difficulty,
        };
        let st = SessionState { time_bits: s.time.to_bits(), sim_tick: s.sim_tick, ..Default::default() };
        let bytes = rhviewer::save::encode_mission_save_with_team(&hdr, &st, &s.scene, s.script.as_ref(), &s.team).unwrap();
        let decoded = rhviewer::save::decode_mission_save(&bytes).unwrap();
        let (back, _) = Session::load_saved_with_progress(
            &test_args(), &game.gd, &game.bank, &game.creator, &mut sys2, &decoded, (1280, 720), &settings, None, |_, _, _| {},
        ).unwrap();
        assert_eq!(back.scene.reinforce, s.scene.reinforce);
        let feet = s.scene.feet_of(new);
        assert_eq!(back.scene.feet_of(new), feet);
        assert!(back.scene.sprites[new].motion.as_deref().unwrap().is_moving());

        for _ in 0..400 {
            step(&mut s, &mut flow);
        }
        let on_map = |p: (f32, f32)| p.0 > 0. && p.1 > 0. && p.0 < s.scene.backdrop.width as f32 && p.1 < s.scene.backdrop.height as f32;
        let at = s.scene.feet_of(new);
        assert!(!on_map(feet) && on_map(at) && s.scene.hero_in_play(new), "{feet:?} -> {at:?}");
    }

    #[test]
    fn session_load_saved_restores_custom_campaign_team() {
        let Some((game, mut sys)) = TestGame::new() else { return };

        let mut c = Campaign::load(&game.gd, 1).unwrap();
        let mission = "Emb01_FoA_EC";
        let mid = c.by_file(mission).unwrap().id.clone();
        c.band = vec![
            rhviewer::campaign::Member::new(0), // RobinHood
            rhviewer::campaign::Member::new(3), // Friar Tuck
            rhviewer::campaign::Member::new(4), // Stuteley
        ];
        c.team = vec![0, 1, 2];
        c.current = Some(mid);
        let mut flow = GameFlow::new(Some(c));
        flow.in_campaign = true;
        flow.mission = Some(mission.to_string());

        let settings = MenuSettings::default();
        let mut s = game.load(&mut sys, mission, &settings, Some(&flow));
        assert_eq!(s.team, vec!["RobinHood", "Friar Tuck", "Stuteley"]);
        play(&mut s, 0.5);
        let hero = s.scene.heroes()[0];
        s.quick_actions.plan_slot(2);
        assert!(s.quick_actions.plan(QuickCommand::Move { hero, target: (400.0, 300.0), run: true }));

        let hdr = SaveHeader {
            version: rhviewer::save::SAVE_VERSION,
            mission_name: s.scene.mission_name.clone(),
            mission_title: mission.to_string(),
            timestamp_secs: 0,
            sim_tick: s.sim_tick,
            in_campaign: true,
            difficulty: settings.difficulty,
        };
        let st = SessionState {
            time_bits: s.time.to_bits(),
            sim_tick: s.sim_tick,
            cam_x: s.cam.x,
            cam_y: s.cam.y,
            cam_zoom: s.cam.zoom,
            selected_heroes: s.sel.heroes.clone(),
            armed: s.armed,
            shield_aim: s.hud.shield_aim,
            script_focus: s.script_focus,
            show_minimap: s.hud.show_minimap,
            show_objectives: s.hud.show_objectives,
            show_enemy_fov: s.hud.show_enemy_fov,
            minimap_reveal: s.hud.reveal.clone(),
            music_track: None,
            music_pos_secs: 0.0,
            music_weights: [0; 3],
            quick_actions: s.quick_actions.clone(),
        };
        let bytes = rhviewer::save::encode_mission_save_with_team(&hdr, &st, &s.scene, s.script.as_ref(), &s.team).unwrap();
        let decoded = rhviewer::save::decode_mission_save(&bytes).unwrap();
        let (loaded, loaded_st) = Session::load_saved_with_progress(
            &test_args(), &game.gd, &game.bank, &game.creator, &mut sys, &decoded,
            (1280, 720), &settings, flow.campaign.as_ref(), |_, _, _| {},
        ).unwrap();
        assert_eq!(loaded.team, s.team);
        assert_eq!(loaded.scene.sprites.len(), s.scene.sprites.len());
        assert_eq!(loaded_st, st);
        assert_eq!(loaded.quick_actions, s.quick_actions);
        assert!(loaded.quick_actions.has(hero, 2));
        assert_eq!(loaded.quick_actions.planning(), Some(2));
    }

    #[test]
    fn options_graphics_toggles_apply_at_load_and_live() {
        let Some((game, mut sys)) = TestGame::new() else { return };

        let mut settings = MenuSettings::default();
        settings.transparent_shadows = false;
        settings.stronger_shadows = true;
        settings.alpha_fov = false;
        settings.display_outlines = true;
        settings.auto_continue_melee = false;

        let mut s = game.load(&mut sys, "H01_Lin_VL", &settings, None);
        assert!(!s.renderer.transparent_shadows);
        assert!(s.renderer.stronger_shadows);
        assert!(!s.alpha_fov);
        assert!(s.renderer.outlines);
        assert!(!s.scene.actions.auto_continue_melee);

        settings.transparent_shadows = true;
        settings.stronger_shadows = false;
        settings.alpha_fov = true;
        settings.display_outlines = false;
        settings.auto_continue_melee = true;
        s.apply_graphics_settings(&settings);
        assert!(s.renderer.transparent_shadows);
        assert!(!s.renderer.stronger_shadows);
        assert!(s.alpha_fov);
        assert!(!s.renderer.outlines);
        assert!(s.scene.actions.auto_continue_melee);
    }

    #[test]
    fn space_pauses_and_tab_toggles_walk_overlay() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let bindings = InputBindings::from_config(rhviewer::input::KeyConfig::fallback(rhviewer::ui::KeySet::Default1));
        let mut dbg = Debug { keys: true, ..Debug::default() };

        let mut s = game.mission(&mut sys, "H01_Lin_VL");
        assert!(!s.paused);
        assert!(!s.hud.paused);
        assert!(!s.hud.show_walk_overlay);

        let shift_space = Event::KeyDown {
            timestamp: 0,
            window_id: 0,
            keycode: Some(Keycode::Space),
            scancode: Some(Scancode::Space),
            keymod: Mod::LSHIFTMOD,
            repeat: false,
            which: 0,
            raw: 0,
        };

        s.input(&key(Scancode::Space, Keycode::Space), &sys, &mut dbg, &bindings);
        assert!(s.paused);
        assert!(s.hud.paused);
        assert!(!dbg.frozen);
        let tick0 = s.sim_tick;
        s.advance(1.0, (1280, 720));
        assert_eq!(s.sim_tick, tick0);

        s.handle_event(&shift_space, &sys, &mut dbg, Mod::LSHIFTMOD, 0, (1280, 720), &bindings);
        assert!(s.paused);
        assert!(s.hud.paused);

        s.input(&key(Scancode::Space, Keycode::Space), &sys, &mut dbg, &bindings);
        assert!(!s.paused);
        assert!(!s.hud.paused);

        s.input(&key(Scancode::Tab, Keycode::Tab), &sys, &mut dbg, &bindings);
        assert!(s.hud.show_walk_overlay);
        s.input(&key(Scancode::Tab, Keycode::Tab), &sys, &mut dbg, &bindings);
        assert!(!s.hud.show_walk_overlay);

        let mut slots = InputBindings::preset_diks(rhviewer::ui::KeySet::Default1);
        InputBindings::rebind_slot(&mut slots, BindAction::UnselectAll.slot(), Scancode::Space);
        InputBindings::rebind_slot(&mut slots, BindAction::SelectAll.slot(), Scancode::Tab);
        let custom = InputBindings::from_dik_slots(&slots);
        s.hud.show_walk_overlay = false;
        s.sel.heroes.clear();
        s.input(&key(Scancode::Tab, Keycode::Tab), &sys, &mut dbg, &custom);
        assert!(!s.hud.show_walk_overlay, "rebound Tab must not toggle the overlay");
        assert!(!s.sel.heroes.is_empty(), "rebound Tab selects all");
        s.input(&key(Scancode::Space, Keycode::Space), &sys, &mut dbg, &custom);
        assert!(!s.paused, "rebound Space must not pause");
        assert!(s.sel.heroes.is_empty(), "rebound Space unselects all");

        s.sel.heroes = s.scene.heroes();
        s.hud.show_walk_overlay = true;
        s.hud.show_enemy_fov = true;
        let esc = key(Scancode::Escape, Keycode::Escape);
        assert!(s.input(&esc, &sys, &mut dbg, &bindings).is_none());
        assert!(!s.hud.show_walk_overlay && !s.hud.show_enemy_fov);
        assert!(!s.sel.heroes.is_empty(), "the first Esc only closes the overlays");
        s.input(&esc, &sys, &mut dbg, &bindings);
        assert!(s.sel.heroes.is_empty());
    }

    #[test]
    fn campaign_purse_disables_under_50_and_standalone_stays_unrestricted() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let bindings = InputBindings::wasd();
        let mut dbg = Debug::default();

        // Campaign mission with £40 (< £50): purse is disabled, cannot be armed or thrown.
        let mut c = Campaign::load(&game.gd, 1).unwrap();
        c.money = 40;
        let mut flow = GameFlow::new(Some(c));
        flow.in_campaign = true;
        flow.mission = Some("H01_Lin_VL".to_string());

        let mut s = game.load(&mut sys, "H01_Lin_VL", &MenuSettings::default(), Some(&flow));
        play(&mut s, 0.5);
        let robin = *s.scene.actions.heroes.keys().find(|&&h| s.scene.sprites[h].label.starts_with("RobinHood")).unwrap();
        let purse_slot = (0..3).find(|&k| s.scene.slot_order(robin, k) == Some(Order::ThrowPurse)).unwrap();
        s.sel.heroes = vec![robin];
        s.sync_hud(&sys);

        assert!(!s.can_afford_purse());
        assert!(!s.hud.purse_available);
        assert!(!s.hud.action_slots.iter().find(|x| x.slot == purse_slot).unwrap().usable);

        s.send(&sys, [&key(Scancode::J, Keycode::J)]);
        assert_eq!(s.armed, None);

        let f = s.scene.feet_of(robin);
        s.fire_armed_at(Order::ThrowPurse, (f.0 + 30.0, f.1));
        assert_eq!(s.scene.actions.heroes[&robin].ammo[purse_slot], 6);

        s.script.as_mut().unwrap().host.purse += 20;
        s.sync_hud(&sys);
        assert!(s.can_afford_purse());
        assert!(s.hud.purse_available);
        assert!(s.hud.action_slots.iter().find(|x| x.slot == purse_slot).unwrap().usable);

        s.send(&sys, [&key(Scancode::J, Keycode::J)]);
        assert_eq!(s.armed, Some(Order::ThrowPurse));

        let mut standalone = game.mission(&mut sys, "H01_Lin_VL");
        play(&mut standalone, 0.5);
        let r2 = *standalone.scene.actions.heroes.keys().find(|&&h| standalone.scene.sprites[h].label.starts_with("RobinHood")).unwrap();
        standalone.sel.heroes = vec![r2];
        standalone.sync_hud(&sys);
        assert!(standalone.can_afford_purse());
        standalone.input(&key(Scancode::J, Keycode::J), &sys, &mut dbg, &bindings);
        assert_eq!(standalone.armed, Some(Order::ThrowPurse));
    }

    #[test]
    fn session_dynamic_music_resolves_campaign_tracks_and_respects_saved_track() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let c = Campaign::load(&game.gd, 1).unwrap();
        let flow = GameFlow::new(Some(c));

        let mut s = game.load(&mut sys, "H01_Lin_VL", &MenuSettings::default(), Some(&flow));
        assert_eq!(s.music.initial_track(), Some("Lincoln_D"));

        let hdr = SaveHeader {
            version: rhviewer::save::SAVE_VERSION,
            mission_name: s.scene.mission_name.clone(),
            mission_title: "H01".to_string(),
            timestamp_secs: 0,
            sim_tick: 50,
            in_campaign: false,
            difficulty: rhviewer::ui::Difficulty::Medium,
        };
        let st = SessionState {
            time_bits: (2.0f64).to_bits(),
            sim_tick: 50,
            cam_x: s.cam.x,
            cam_y: s.cam.y,
            cam_zoom: s.cam.zoom,
            selected_heroes: s.sel.heroes.clone(),
            armed: None,
            shield_aim: None,
            script_focus: None,
            show_minimap: true,
            show_objectives: true,
            show_enemy_fov: false,
            minimap_reveal: Default::default(),
            music_track: Some("Cast_Fight".to_string()),
            music_pos_secs: 3.5,
            music_weights: [0; 3],
            quick_actions: Default::default(),
        };
        let bytes = rhviewer::save::encode_mission_save_with_team(&hdr, &st, &s.scene, s.script.as_ref(), &s.team).unwrap();
        let decoded = rhviewer::save::decode_mission_save(&bytes).unwrap();
        let (mut loaded, loaded_st) = Session::load_saved_with_progress(
            &test_args(), &game.gd, &game.bank, &game.creator, &mut sys, &decoded,
            (1280, 720), &MenuSettings::default(), flow.campaign.as_ref(), |_, _, _| {},
        ).unwrap();
        assert_eq!(loaded.music.current_mood(), rhviewer::audio::MusicMood::Fight);
        assert_eq!(loaded.music.active_track(), Some("Cast_Fight"));

        let mut audio = Audio::new_offline(&game.gd).unwrap();
        resume_level_audio(&mut audio, &loaded.scene, loaded.music.initial_track(), loaded_st.music_track.as_deref(), loaded_st.music_pos_secs);
        assert_eq!(audio.current_music().map(|(n, _)| n), Some("Cast_Fight"));

        loaded.sim_tick = 55;
        loaded.update_music(&mut audio);
        assert_eq!(audio.current_music().map(|(n, _)| n), Some("Cast_Fight"));

        let guard = s.scene.ai.npcs.iter().position(|n| n.role == rhviewer::ai::Role::Guard && !s.scene.sprites[n.sprite].hidden).unwrap();
        start_level_audio(&mut audio, &s.scene, s.music.initial_track());
        assert_eq!(audio.current_music().map(|(n, _)| n), Some("Lincoln_D"));
        s.scene.ai.npcs[guard].main = rhviewer::ai::main_state::SEEKING;
        s.sim_tick = 1;
        s.update_music(&mut audio);
        assert_eq!(audio.current_music().map(|(n, _)| n), Some("Cast_Alarm"));
    }

    #[test]
    fn plan_mode_captures_item_crouch_and_drop_orders() {
        // Review R26 P2-3: ground / self items, crouch and drop are stored, not carried out.
        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "H01_Lin_VL");
        play(&mut s, 0.5);
        let robin = s.sel.heroes[0];
        s.sel.heroes = vec![robin];
        let p = s.scene.feet_of(robin);
        let at = (p.0 + 50.0, p.1);
        s.quick_actions.plan_slot(0);
        s.fire_armed_at(Order::ThrowPurse, at);
        s.fire_armed_at(Order::Whistle, at);
        s.crouch(true);
        assert!(!s.scene.crouched(robin), "the crouch was planned, not done");
        assert!(!s.scene.actions.heroes[&robin].busy(), "nothing thrown");
        s.quick_actions.end_plan();
        assert!(s.quick_actions.has(robin, 0));
        // Launching replays the crouch (the purse and whistle need items Robin may lack: they
        // fail the launch check, which keeps the slot).
        s.quick_actions.clear_all(Some(robin));
        s.quick_actions.plan_slot(0);
        s.crouch(true);
        s.quick_actions.end_plan();
        s.launch_quick_actions(Some(robin), 0);
        assert!(!s.quick_actions.has(robin, 0));
        for _ in 0..40u64 {
            s.step_quick_action();
            play(&mut s, 0.04);
        }
        assert!(s.scene.crouched(robin), "the planned crouch was carried out");
    }

    #[test]
    fn a_direct_order_stops_the_running_quick_action() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "H01_Lin_VL");
        play(&mut s, 0.5);
        let robin = s.sel.heroes[0];
        s.sel.heroes = vec![robin];
        let rf = s.scene.feet_of(robin);
        s.quick_actions.plan_slot(0);
        for k in 1..=3 {
            assert!(s.quick_actions.plan(QuickCommand::Move { hero: robin, target: (rf.0 + 40.0 * k as f32, rf.1), run: false }));
        }
        s.quick_actions.end_plan();
        s.launch_quick_actions(Some(robin), 0);
        s.step_quick_action();
        assert!(s.quick_actions.is_playing());
        let back = s.cam.to_screen(rf.0 - 40.0, rf.1);
        s.send(&sys, &click(MouseButton::Right, (back.x, back.y)));
        assert!(!s.quick_actions.is_playing(), "the sequence is dropped");
        s.quick_actions.plan_slot(1);
        s.quick_actions.plan(QuickCommand::Move { hero: robin, target: (rf.0 + 80.0, rf.1), run: false });
        s.quick_actions.end_plan();
        s.launch_quick_actions(Some(robin), 1);
        s.crouch(true);
        assert!(!s.quick_actions.is_playing());
    }

    #[test]
    fn speed_keys_step_the_clock_and_orders_wait_out_a_pause() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let bindings = InputBindings::wasd();
        let mut dbg = Debug::default();
        let mut s = game.mission(&mut sys, "H01_Lin_VL");
        play(&mut s, 0.5);
        let faster = key(Scancode::RightBracket, Keycode::RightBracket);
        let slower = key(Scancode::LeftBracket, Keycode::LeftBracket);
        for want in [2.0, 3.0, 3.0] {
            s.input(&faster, &sys, &mut dbg, &bindings);
            assert_eq!(s.speed, want);
        }
        assert_eq!(s.hud.speed, 3.0);
        let t0 = s.sim_tick;
        s.advance(1.0, (1280, 720));
        assert!((74..=76).contains(&(s.sim_tick - t0)), "3x: 75 ticks in a second");
        for want in [2.0, 1.0, 0.5, 0.5] {
            s.input(&slower, &sys, &mut dbg, &bindings);
            assert_eq!(s.speed, want);
        }
        let t0 = s.sim_tick;
        s.advance(1.0, (1280, 720));
        assert!((12..=13).contains(&(s.sim_tick - t0)), "0.5x: half the ticks");
        s.speed = 1.0;

        // Pause (the Pause key), give a move, nothing happens until the clock runs again.
        s.input(&key(Scancode::Pause, Keycode::Pause), &sys, &mut dbg, &bindings);
        assert!(s.paused);
        let robin = s.sel.heroes[0];
        s.sel.heroes = vec![robin];
        let rf = s.scene.feet_of(robin);
        let to = s.cam.to_screen(rf.0 + 60.0, rf.1);
        s.send(&sys, &click(MouseButton::Right, (to.x, to.y)));
        s.advance(1.0, (1280, 720));
        assert_eq!(s.scene.feet_of(robin), rf, "paused: the hero waits");
        s.input(&key(Scancode::Pause, Keycode::Pause), &sys, &mut dbg, &bindings);
        assert!(!s.paused);
        play(&mut s, 1.0);
        assert!(s.scene.feet_of(robin).0 > rf.0 + 10.0, "unpaused: the order runs");
    }

    /// The gamepad's outputs, dispatched as `run_game` does: events with the pad's modifiers, commands to the session.
    fn pad_feed<C>(s: &mut Session<'_, C>, sys: &TextSystem, out: Vec<PadOutput>) -> Vec<UiAction> {
        let mut actions = Vec::new();
        for o in out {
            let a = match o {
                PadOutput::Event { ev, mods } => {
                    s.handle_event(&ev, sys, &mut Debug::default(), mods, 0, (1280, 720), &InputBindings::wasd())
                }
                PadOutput::Command(c) => s.pad_command(c),
            };
            actions.extend(a);
        }
        actions
    }

    fn pad_button(m: &mut rhviewer::input::gamepad::GamepadMapper, b: sdl3::gamepad::Button, down: bool) -> Vec<PadOutput> {
        let which = sdl3::joystick::JoystickId::new(1);
        let ev = if down {
            Event::GamepadButtonDown { timestamp: 0, which, button: b }
        } else {
            Event::GamepadButtonUp { timestamp: 0, which, button: b }
        };
        m.handle(&ev, PadContext::Playing).unwrap()
    }

    fn pad_axis(m: &mut rhviewer::input::gamepad::GamepadMapper, axis: sdl3::gamepad::Axis, v: f32) -> Vec<PadOutput> {
        let ev = Event::GamepadAxisMotion { timestamp: 0, which: sdl3::joystick::JoystickId::new(1), axis, value: (v * 32767.0) as i16 };
        m.handle(&ev, PadContext::Playing).unwrap()
    }

    /// A pad plays a mission through the same events as the mouse and keys **[eng]**: A + stick box-selects, X orders a
    /// move, LT adds to the selection, the D-pad cycles heroes, Back pauses, LT + D-pad sets the speed, B deselects and
    /// Start opens the pause menu.
    #[test]
    fn a_gamepad_plays_the_mission_through_mouse_and_key_events() {
        use sdl3::gamepad::{Axis, Button};
        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "H02_Not_EC");
        play(&mut s, 0.5);
        let view = (1280, 720);
        let heroes = s.scene.heroes();
        let robin = heroes[0];
        let mut pad = rhviewer::input::gamepad::GamepadMapper::new(true, 1.0);
        pad.added(1);
        let both = |m: &mut rhviewer::input::gamepad::GamepadMapper, b| {
            let mut out = pad_button(m, b, true);
            out.extend(pad_button(m, b, false));
            out
        };

        // B = Esc: deselect.
        assert!(!s.sel.heroes.is_empty());
        pad_feed(&mut s, &sys, both(&mut pad, Button::East));
        assert!(s.sel.heroes.is_empty());

        // Hold A and push the stick down-right across Robin's feet: a box selection.
        let feet = s.scene.feet_of(robin);
        let at = s.cam.to_screen(feet.0 as f32, feet.1 as f32);
        pad.mouse_moved(at.x - 30.0, at.y - 30.0);
        pad_feed(&mut s, &sys, pad_button(&mut pad, Button::South, true));
        pad_axis(&mut pad, Axis::LeftX, 0.8);
        pad_axis(&mut pad, Axis::LeftY, 0.8);
        while pad.cursor().0 < at.x + 20.0 || pad.cursor().1 < at.y + 20.0 {
            let out = pad.update(1.0 / 60.0, view, PadContext::Playing);
            assert!(!out.is_empty(), "the cursor moves");
            pad_feed(&mut s, &sys, out);
        }
        pad_axis(&mut pad, Axis::LeftX, 0.0);
        pad_axis(&mut pad, Axis::LeftY, 0.0);
        pad_feed(&mut s, &sys, pad_button(&mut pad, Button::South, false));
        assert!(s.sel.heroes.contains(&robin), "box select: {:?}", s.sel.heroes);
        s.sel.heroes = vec![robin];

        // X on open ground: Robin walks there.
        let rf = s.scene.feet_of(robin);
        let to = s.cam.to_screen(rf.0 as f32 + 60.0, rf.1 as f32);
        pad.mouse_moved(to.x, to.y);
        pad_feed(&mut s, &sys, both(&mut pad, Button::West));
        play(&mut s, 1.0);
        assert!(s.scene.feet_of(robin).0 > rf.0 + 10.0, "X orders a move");

        // D-pad left / right: the previous / next hero alone.
        assert!(heroes.len() > 1);
        {
            pad_feed(&mut s, &sys, both(&mut pad, Button::DPadRight));
            assert_eq!(s.sel.heroes, [heroes[1]]);
            pad_feed(&mut s, &sys, both(&mut pad, Button::DPadLeft));
            pad_feed(&mut s, &sys, both(&mut pad, Button::DPadLeft));
            assert_eq!(s.sel.heroes, [*heroes.last().unwrap()]);
            // LT + A on a hero adds him (the Shift layer).
            let other = heroes[1];
            s.sel.heroes = vec![robin];
            let f = s.scene.feet_of(other);
            let p = s.cam.to_screen(f.0 as f32, f.1 as f32 - 20.0);
            assert!((0.0..1280.0).contains(&p.x) && (0.0..600.0).contains(&p.y), "{p:?} on screen");
            pad.mouse_moved(p.x, p.y);
            pad_axis(&mut pad, Axis::TriggerLeft, 1.0);
            pad_feed(&mut s, &sys, both(&mut pad, Button::South));
            pad_axis(&mut pad, Axis::TriggerLeft, 0.0);
            assert!(s.sel.heroes.contains(&robin) && s.sel.heroes.contains(&other), "{:?}", s.sel.heroes);
        }
        // D-pad down selects everyone.
        pad_feed(&mut s, &sys, both(&mut pad, Button::DPadDown));
        assert_eq!(s.sel.heroes, heroes);

        // Back toggles the pause; LT + D-pad right / left steps the speed.
        pad_feed(&mut s, &sys, both(&mut pad, Button::Back));
        assert!(s.paused && s.hud.paused);
        pad_feed(&mut s, &sys, both(&mut pad, Button::Back));
        assert!(!s.paused);
        pad_axis(&mut pad, Axis::TriggerLeft, 1.0);
        pad_feed(&mut s, &sys, both(&mut pad, Button::DPadRight));
        assert_eq!(s.speed, 2.0);
        pad_feed(&mut s, &sys, both(&mut pad, Button::DPadLeft));
        assert_eq!(s.speed, 1.0);
        // LT + D-pad up: the rewind request.
        assert_eq!(pad_feed(&mut s, &sys, both(&mut pad, Button::DPadUp)), [UiAction::Rewind]);
        pad_axis(&mut pad, Axis::TriggerLeft, 0.0);

        // R3 crouches the selection, again stands it up.
        s.sel.heroes = vec![robin];
        pad_feed(&mut s, &sys, both(&mut pad, Button::RightStick));
        play(&mut s, 0.5);
        assert!(s.scene.crouched(robin), "R3 crouches");
        pad_feed(&mut s, &sys, both(&mut pad, Button::RightStick));
        play(&mut s, 0.5);
        assert!(!s.scene.crouched(robin), "R3 again stands up");

        // Start: the pause menu, also with heroes selected (Esc would deselect first).
        assert_eq!(pad_feed(&mut s, &sys, both(&mut pad, Button::Start)), [UiAction::OpenPauseMenu]);
        assert_eq!(s.sel.heroes, [robin]);

        // Under a story popup the commands do nothing; A closes it like a click.
        s.script.as_mut().unwrap().host.open_popup(UiEvent::Popup { text: 0 });
        assert!(s.popup_open());
        pad_feed(&mut s, &sys, both(&mut pad, Button::Back));
        assert!(!s.paused);
        pad_feed(&mut s, &sys, both(&mut pad, Button::South));
        assert!(!s.popup_open());
    }

    /// D-pad up arms the lead hero's action slots in turn, then disarms.
    #[test]
    fn the_dpad_cycles_the_action_slots() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let (mut s, robin, _, _) = shooting_session(&game, &mut sys);
        s.sel.heroes = vec![robin];
        s.armed = None;
        let slots: Vec<Order> = (0..3).filter_map(|i| s.scene.slot_order(robin, i)).collect();
        assert!(!slots.is_empty());
        let mut seen = Vec::new();
        for _ in 0..slots.len() {
            s.pad_command(PadCommand::CycleActionSlot);
            seen.extend(s.armed);
        }
        assert_eq!(seen, slots);
        s.pad_command(PadCommand::CycleActionSlot);
        assert_eq!(s.armed, None);
        s.pad_command(PadCommand::CycleActionSlot);
        assert_eq!(s.armed, Some(slots[0]));
    }

    #[test]
    fn history_keeps_rewind_snapshots_and_asks_for_autosaves() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let flow = GameFlow::new(None);
        let settings = MenuSettings::default();
        let mut sys2 = sys.clone();
        let mut s = game.load(&mut sys, "H01_Lin_VL", &settings, Some(&flow));
        play(&mut s, 0.5);
        while s.popup_open() {
            if let Some(rt) = s.script.as_mut() {
                rt.close_popup();
            }
            s.dialog_popups.clear();
            play(&mut s, TICK_SECONDS);
        }
        let start = s.time;
        let mut autosaves = vec![];
        while s.time - start < 200.0 {
            if s.keep_history(&sys, &flow, None) {
                autosaves.push((s.time - start).round());
            }
            play(&mut s, 1.0);
        }
        assert!(autosaves.len() == 2 && autosaves[0] == 5.0 && (185.0..=186.0).contains(&autosaves[1]), "{autosaves:?}");
        assert_eq!(s.rewind.len(), REWIND_KEEP);
        let newest = s.rewind.back().unwrap().0;
        let (t, bytes) = s.take_rewind().unwrap();
        assert!(s.time - t >= REWIND_MIN_SECS && s.rewind.back().is_none_or(|b| b.0 < t));
        assert!(t <= newest);
        let decoded = rhviewer::save::decode_mission_save(&bytes).unwrap();
        let (back, _) = Session::load_saved_with_progress(
            &test_args(), &game.gd, &game.bank, &game.creator, &mut sys2, &decoded, (1280, 720), &settings, None, |_, _, _| {},
        )
        .unwrap();
        assert_eq!(back.time, t, "back to the snapshot's moment");
        // Nothing old enough right after a fresh snapshot of a new session.
        s.rewind.clear();
        s.rewind.push_back((s.time - 1.0, vec![]));
        assert!(s.take_rewind().is_none());
    }

    #[test]
    fn quick_launch_distinguishes_opponents_from_a_carried_body() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "H01_Lin_VL");
        play(&mut s, 0.5);
        let hero = s.sel.heroes[0];
        let guard = s.scene.ai.npcs.iter().find(|n| !s.scene.sprites[n.sprite].hidden && !s.scene.is_down(n.sprite)).unwrap().sprite;
        let drop = QuickCommand::Drop { hero };
        let crouch = QuickCommand::Crouch { hero, crouch: true };
        assert!(!s.quick_command_valid(&drop));
        s.scene.actions.heroes.get_mut(&hero).unwrap().carrying = Some(guard);
        assert!(s.quick_command_valid(&drop));
        s.quick_actions.plan_slot(0);
        s.crouch(true);
        assert_eq!(s.quick_actions.icons(hero, &s.scene)[0], Some(rhviewer::actions::quick::icon::CROUCH));
        assert!(s.quick_command_valid(&crouch));
        s.scene.ai.fights.insert((hero, guard));
        assert!(!s.quick_command_valid(&drop));
        assert!(s.quick_command_valid(&crouch));
        assert!(s.quick_command_valid(&QuickCommand::Move { hero, target: (0., 0.), run: false }));
    }

    #[test]
    fn launch_keeps_a_slot_whose_order_can_no_longer_be_done() {
        // Review R26 P3-1: `FUN_004904c0` checks every order with the PC's accept vfunc first.
        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "H01_Lin_VL");
        play(&mut s, 0.5);
        let robin = s.sel.heroes[0];
        let Some(&guard) = s.scene.actions.npcs.iter().find(|(_, n)| !n.is_civilian && !n.down()).map(|(k, _)| k) else { return };
        s.quick_actions.plan_slot(0);
        s.quick_actions.plan(QuickCommand::Action { hero: robin, order: Order::Punch, target: guard });
        s.quick_actions.end_plan();
        s.scene.actions.npcs.get_mut(&guard).unwrap().state = rhviewer::actions::NpcState::Dead;
        s.launch_quick_actions(Some(robin), 0);
        assert!(s.quick_actions.has(robin, 0), "the slot is kept (msg 2)");
        assert!(!s.quick_actions.is_playing());
    }

    #[test]
    fn plan_button_and_horn_run_first_quick_actions() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "H01_Lin_VL");
        play(&mut s, 0.5);
        let robin = s.sel.heroes[0];
        let rf = s.scene.feet_of(robin);
        let dest = (rf.0 + 60.0, rf.1);
        let scr = s.cam.to_screen(dest.0, dest.1);
        s.apply_hud(&UiAction::SoundHorn, (1280, 720), false);
        assert_eq!(s.quick_actions.planning(), None);
        s.apply_hud(&UiAction::PlanQuickAction(None), (1280, 720), false);
        assert_eq!(s.quick_actions.planning(), Some(0));
        s.send(&sys, &click(MouseButton::Right, (scr.x, scr.y)));
        s.sync_hud(&sys);
        assert!(s.quick_actions.has(robin, 0));
        assert!(!s.scene.sprites[robin].motion.as_deref().is_some_and(|m| m.is_moving()));
        assert!(s.hud.quick_action_ready);
        assert!(s.hud.heroes.iter().any(|h| h.sprite_idx == robin && h.quick_icon.map(|i| i.is_some()) == [true, false, false]));
        assert_eq!(s.quick_actions.planning(), None);
        let icon = s.hud.heroes.iter().find(|h| h.sprite_idx == robin).unwrap().quick_icon[0];
        assert!(matches!(icon, Some(0) | Some(1)), "{icon:?}");
        let marks = s.quick_actions.markers(&s.scene, &s.sel.heroes, None, 0);
        assert!(marks.iter().any(|m| m.hero == robin && m.slot == 0));
        assert!(s.quick_actions.markers(&s.scene, &[], None, 0).is_empty(), "not selected, not hovered");
        for t in 0..32 {
            for selected in [&[][..], &[robin][..]] {
                let on = !s.quick_actions.markers(&s.scene, selected, Some((None, 0)), t).is_empty();
                assert_eq!(on, t % 16 < 11, "horn hover at {t}, selected {selected:?}");
            }
        }

        s.apply_hud(&UiAction::SoundHorn, (1280, 720), false);
        assert_eq!(s.quick_actions.planning(), None);
        assert!(s.quick_actions.is_playing());
        assert!(!s.quick_actions.has(robin, 0), "QuickActions are one-shot");
        s.step_quick_action();
        s.sync_hud(&sys);
        assert!(s.hud.quick_action_playing);
        assert!(s.scene.sprites[robin].motion.as_deref().is_some_and(|m| m.is_moving()) || s.scene.actions.heroes[&robin].busy());

        s.apply_hud(&UiAction::PlanQuickAction(None), (1280, 720), false);
        assert!(s.quick_actions.plan(QuickCommand::Move { hero: robin, target: dest, run: false }));
        s.apply_hud(&UiAction::ClearQuickAction(Some(robin), 0), (1280, 720), false);
        assert!(!s.quick_actions.has(robin, 0));
        assert_eq!(s.quick_actions.planning(), None);
    }

    #[test]
    fn combat_drag_uses_each_fighters_facing_and_bypasses_planning() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "H02_Not_EC");
        play(&mut s, 0.5);
        let fighters: Vec<_> = s.scene.heroes().into_iter().filter(|&h| {
            let slots = s.scene.hero_strikes(h);
            slots.contains(&3) && slots.contains(&4)
        }).take(2).collect();
        assert_eq!(fighters.len(), 2);
        s.sel.heroes = fighters.clone();
        for (&h, dir) in fighters.iter().zip([4, 12]) {
            let target = *s.scene.actions.npcs.keys().find(|&&v| {
                !s.scene.sprites[v].hidden && s.scene.is_hostile_npc(v)
                    && s.scene.can_order(h, Order::Sword, v).is_ok()
            }).unwrap();
            s.scene.sprites[h].motion.as_deref_mut().unwrap().dir = dir;
            s.scene.ai.fights.insert((h, target));
        }
        s.quick_actions.plan_slot(0);
        assert!(s.combat_stroke(&[(0., 0.), (0., 60.), (0., 125.)], None, s.tick()));
        assert!(!s.quick_actions.any_first());
        for h in fighters {
            assert!(s.scene.actions.heroes[&h].busy());
        }
    }

    /// `0x4e1aa1..0x4e1aa9`: in a fight any drag is a stroke. Before one, only a drag begun on an enemy.
    #[test]
    fn right_drag_strikes_in_a_fight_or_opens_one() {
        use rhviewer::actions::sword::{SwordDrag, anim_of_strike, combat_drag};

        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut s = game.mission(&mut sys, "H01_Lin_VL");
        play(&mut s, 0.5);
        s.scene.ai.enabled = false;
        let robin = *s
            .scene
            .actions
            .heroes
            .keys()
            .find(|&&h| s.scene.sprites[h].label.starts_with("RobinHood"))
            .unwrap();
        s.sel.heroes = vec![robin];
        let r_layer = s.scene.sprites[robin].motion.as_deref().map(|m| m.layer);
        let tick = s.tick();
        let mut targets: Vec<usize> = s
            .scene
            .actions
            .npcs
            .keys()
            .copied()
            .filter(|&v| {
                !s.scene.sprites[v].hidden
                    && s.scene.is_hostile_npc(v)
                    && s.scene.can_order(robin, Order::Sword, v).is_ok()
                    && s.scene.sprites[v].motion.as_deref().map(|m| m.layer) == r_layer
            })
            .collect();
        targets.sort_by_key(|&v| rhviewer::actions::ground_dist(s.scene.feet_of(robin), s.scene.feet_of(v)) as i64);
        let (v, p) = targets
            .into_iter()
            .find_map(|v| {
                let f = s.scene.feet_of(v);
                [20.0, 30.0, 40.0, 10.0].into_iter().find_map(|dy| {
                    let pt = (f.0, f.1 - dy);
                    (game::pick_npc(&s.scene, pt, tick) == Some(v))
                        .then_some((v, pt))
                })
            })
            .expect("hostile enemy on Robin's layer in H01");
        s.cam.zoom = 1.0;
        s.cam.x = p.0 - 640.0;
        s.cam.y = p.1 - 360.0;
        let at = (640.0, 360.0);

        let pts = [at, (at.0 + 45.0, at.1), (at.0 + 90.0, at.1), (at.0 + 135.0, at.1)];
        let bindings = InputBindings::wasd();
        let mut dbg = Debug::default();
        let busy = |s: &TestSession| s.scene.actions.heroes[&robin].busy();
        for (off, fighting, strikes) in [(200.0, false, false), (0.0, false, true), (200.0, true, true)] {
            s.scene.cancel_actions(&[robin]);
            if fighting {
                s.scene.ai.fights.insert((robin, v));
            }
            s.cam.y = p.1 - 360.0 + off;
            let cam0 = (s.cam.x, s.cam.y);
            let [down, _] = click(MouseButton::Right, pts[0]);
            s.input(&down, &sys, &mut dbg, &bindings);
            assert_eq!(s.sel.combat_drag.is_some(), strikes);
            if !strikes {
                s.sel.cancel_drag();
                continue;
            }
            for &(mx, my) in &pts[1..] {
                s.input(&motion(mx, my), &sys, &mut dbg, &bindings);
            }
            let [_, up] = click(MouseButton::Right, pts[3]);
            s.input(&up, &sys, &mut dbg, &bindings);
            assert!(s.sel.combat_drag.is_none());
            assert_eq!((s.cam.x, s.cam.y), cam0, "a stroke must not pan the camera");
            assert!(busy(&s));
        }
        let dir = rhviewer::anim::dir_vector(s.scene.sprites[robin].motion.as_deref().unwrap().dir);
        let SwordDrag::Strike(slot) = combat_drag(&pts, dir) else { panic!("no stroke") };
        let expected_anim = anim_of_strike(slot).unwrap();

        let mut hit_anim = false;
        for _ in 0..200 {
            if let Some(rt) = s.script.as_mut() {
                rt.close_popup();
            }
            s.advance(TICK_SECONDS, (1280, 720));
            if s.scene.actions.heroes[&robin].action() == Some(expected_anim) {
                hit_anim = true;
                break;
            }
        }
        assert!(hit_anim, "expected Robin to play strike anim {expected_anim}");
    }

    /// P2-2 regression: closing the Options menu with a different difficulty must not rescale
    /// already-spawned soldiers' health or skills mid-mission.
    #[test]
    fn apply_graphics_settings_does_not_rescale_live_soldiers() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut settings = MenuSettings::default();
        settings.difficulty = rhviewer::ui::Difficulty::Hard;
        let mut s = game.load(&mut sys, "Emb01_FoA_EC", &settings, None);
        assert_eq!(s.scene.difficulty(), 2);

        let guard = s
            .scene
            .ai
            .npcs
            .iter()
            .find(|n| {
                n.role == rhviewer::ai::Role::Guard
                    && !s.scene.actions.npcs[&n.sprite].armoured
                    && s.scene.melee_skill(n.sprite) > 0
            })
            .expect("non-armoured enemy soldier")
            .sprite;
        // Wound the guard to 1 HP to catch both max_health rescaling and clamp drift.
        s.scene.actions.npcs.get_mut(&guard).unwrap().health = 1;
        let max_before = s.scene.actions.npcs[&guard].max_health;
        let hp_before = s.scene.actions.npcs[&guard].health;
        let skill_before = s.scene.melee_skill(guard);

        settings.difficulty = rhviewer::ui::Difficulty::Easy;
        s.apply_graphics_settings(&settings);

        assert_eq!(s.scene.difficulty(), 2);
        assert_eq!(s.scene.actions.npcs[&guard].max_health, max_before);
        assert_eq!(s.scene.actions.npcs[&guard].health, hp_before);
        assert_eq!(s.scene.melee_skill(guard), skill_before);
    }

    /// P1-1 regression: in a campaign session with 100 gold and mission-local `actions.purse == 0`,
    /// `Session::load` propagates campaign money into `Scene` so `beggar_cursor` returns
    /// `Some(true)` and `order_give_money` succeeds.
    #[test]
    fn session_beggar_uses_campaign_money() {
        let Some((game, mut sys)) = TestGame::new() else { return };
        let mut camp = Campaign::load(&game.gd, 1).unwrap();
        camp.money = 100;
        let mut flow = GameFlow::new(Some(camp));
        flow.in_campaign = true;
        let mut s = game.load(&mut sys, "H12_Not_MP", &MenuSettings::default(), Some(&flow));
        assert_eq!(s.scene.actions.purse, 0);
        let hero = s
            .scene
            .heroes()
            .into_iter()
            .find(|&h| s.scene.actions.heroes.get(&h).and_then(|x| x.stats.as_ref()).is_some_and(|st| st.named))
            .expect("named hero");
        // A beggar with something left to sell: paid-out ones refuse payment.
        let beggar = s.scene.world.beggars.beggars.iter().map(|b| b.sprite).find(|&b| s.scene.beggar_for(hero, b)).expect("H12 beggar");
        assert_eq!(s.scene.beggar_cursor(hero, beggar), Some(true));
        assert!(s.scene.order_give_money(hero, beggar).is_ok());
    }

    /// `RecordMove` style 2 (class 6, `0x57430e`; York's guarded exits): the player's click waits for the arrival.
    #[test]
    fn a_protected_script_walk_queues_the_players_order() {
        use rhviewer::script::world::{handle, tag};
        use rhvm::{RecordedAction as A, Sequence, SequenceStep};
        let Some((game, mut sys)) = TestGame::new() else { return };
        let flow = in_sherwood(Campaign::load(&game.gd, 1).unwrap());
        let mut s = game.load(&mut sys, rhviewer::campaign::HQ_FILE, &MenuSettings::default(), Some(&flow));
        play(&mut s, 1.0);
        let robin = *s.scene.heroes().iter().find(|&&h| !s.scene.sprites[h].hidden && s.scene.sprites[h].label.starts_with("RobinHood")).unwrap();
        let start = s.scene.feet_of(robin);
        let nav = s.scene.nav.as_ref().unwrap();
        let area = nav.resolve(start, None, 32).unwrap().0;
        let mut spots = [(-120.0, 0.0), (120.0, 0.0), (0.0, 90.0), (0.0, -90.0)]
            .map(|(dx, dy)| (start.0 + dx, start.1 + dy))
            .into_iter()
            .filter(|&p| nav.resolve(p, None, 0).is_some_and(|(a, _)| a == area));
        let (back, wanted) = (spots.next().unwrap(), spots.next().unwrap());
        let rt = s.script.as_mut().unwrap();
        rt.player.running.clear();
        let actor = handle(tag::ACTOR, rt.host.world.entity_of_sprite(robin).unwrap());
        let location = rt.host.world.temp_location(back, 0) as u32;
        rt.player.launch(Sequence { steps: vec![SequenceStep { level: 0, action: A::Move { actor, location, style: 2 } }] });
        play(&mut s, 0.2);
        assert_eq!(s.plan_each(&[robin], |hero| QuickCommand::Move { hero, target: wanted, run: false }), None);
        let near = |s: &Session<'_, _>, p: (f32, f32)| (s.scene.feet_of(robin).0 - p.0).hypot(s.scene.feet_of(robin).1 - p.1) < 24.0;
        let mut arrived = [None; 2];
        for k in 0..500 {
            s.step_quick_action();
            play(&mut s, 0.04);
            for (a, p) in arrived.iter_mut().zip([back, wanted]) {
                if near(&s, p) {
                    a.get_or_insert(k);
                }
            }
        }
        assert!(arrived[0].is_some() && arrived[0] < arrived[1], "{arrived:?}");
    }

    /// Playtest (round 41): in a crowded Sherwood some walk orders were undone. The camp's work
    /// routines (`sherwood.scb` `MakeRandom*Actions`: walk to a work spot, play anims, walk back
    /// to duty) kept running on a hero the player had ordered away: the delegated move "arrived"
    /// when the player's walk ended and the next steps walked him back. A direct order now drops
    /// the hero's sequence steps (`ScriptRuntime::player_ordered`).
    #[test]
    fn player_order_ends_a_heros_script_work_routine() {
        use rhviewer::script::world::{handle, tag};
        use rhvm::{RecordedAction as A, Sequence, SequenceStep};
        let Some((game, mut sys)) = TestGame::new() else { return };
        let flow = in_sherwood(Campaign::load(&game.gd, 1).unwrap());
        let mut s = game.load(&mut sys, rhviewer::campaign::HQ_FILE, &MenuSettings::default(), Some(&flow));
        play(&mut s, 1.0);
        let robin = *s.scene.heroes().iter().find(|&&h| !s.scene.sprites[h].hidden && s.scene.sprites[h].label.starts_with("RobinHood")).unwrap();
        let start = s.scene.feet_of(robin);
        let rt = s.script.as_mut().unwrap();
        let e = rt.host.world.entities.iter().position(|en| en.sprite == Some(robin)).unwrap();
        let actor = handle(tag::ACTOR, e);
        // A work routine like `CustomRecordWork` + `CustomRecordReturnToDuty`: to the beer spot
        // (location 214, `MakeRandomBeerActions`), drink, back to a duty point.
        let duty = rt.host.world.locations.iter().position(|l| !l.is_sector()).unwrap();
        let step = |level, action| SequenceStep { level, action };
        rt.player.launch(Sequence {
            steps: vec![
                step(1, A::Move { actor, location: handle(tag::LOCATION, 214), style: 0 }),
                step(2, A::PlayAnim { actor, anim_id: 248 }),
                step(3, A::Move { actor, location: handle(tag::LOCATION, duty), style: 0 }),
            ],
        });
        play(&mut s, 0.5);
        assert!(s.scene.sprites[robin].motion.as_deref().is_some_and(|m| m.is_moving()), "the routine walks Robin");
        let nav = s.scene.nav.as_ref().unwrap();
        let target = [(-120.0, 0.0), (120.0, 0.0), (0.0, 90.0), (0.0, -90.0)]
            .into_iter()
            .map(|(dx, dy)| (start.0 + dx, start.1 + dy))
            .find(|&p| nav.resolve(p, None, 0).is_some_and(|(a, _)| nav.areas[a].layer == 0))
            .unwrap();
        s.cam = rhviewer::render::Camera::centered_on(target, (1280, 720), 1.0);
        let at = s.cam.to_screen(target.0, target.1);
        s.sel.heroes = vec![robin];
        s.send(&sys, &click(MouseButton::Right, (at.x, at.y)));
        for _ in 0..(20 * 25) {
            play(&mut s, 0.04);
            if !s.scene.sprites[robin].motion.as_deref().is_some_and(|m| m.is_moving()) {
                break;
            }
        }
        play(&mut s, 4.0);
        let f = s.scene.feet_of(robin);
        assert!((f.0 - target.0).hypot(f.1 - target.1) < 24.0, "Robin ended at {f:?}, ordered to {target:?}");
        let rt = s.script.as_ref().unwrap();
        assert!(rt.player.running.iter().all(|r| r.seq.steps.iter().all(|st| r.level.is_some_and(|l| st.level <= l))));
        assert!(rt.host.world.entities[e].moving.is_none());
    }
}

/// `State::Playing` input that comes before [`Session::handle_event`]: the HQ `M` key that opens the
/// campaign map. Returns `true` when consumed.
fn playing_shortcut<C>(session: Option<&mut Session<'_, C>>, ev: &Event, flow: &mut GameFlow, dbg: &mut Debug) -> bool {
    let Some(s) = session else { return false };
    if flow.in_hq()
        && !s.popup_open()
        && !dbg.keys
        && matches!(ev, Event::KeyDown { keycode: Some(Keycode::M), repeat: false, .. })
    {
        flow.open_map();
        return true;
    }
    false
}

struct CombatDrag {
    hero: usize,
    /// Begun on this enemy outside a fight.
    opens: Option<usize>,
    points: Vec<(f32, f32)>,
}

type WalkKey = (usize, usize, (f32, f32), (f32, f32), u64);
/// Selected heroes, their feet, line start, rounded line end, and the second.
type LineKey = (Vec<usize>, Vec<(f32, f32)>, (f32, f32), (i32, i32), u64);

#[derive(Default)]
struct Selection {
    heroes: Vec<usize>,
    ground_clicks: ClickTracker,
    /// Last firing spot of the bow preview, with what it was searched for.
    walk_stop: Option<(WalkKey, Option<(f32, f32)>)>,
    line_start: Option<(f32, f32)>,
    /// Right button press (x0, y0) and current (x, y) of a formation-line drag, screen pixels.
    line_drag: Option<(f32, f32, f32, f32)>,
    /// Last formation preview while line-dragging, cached to avoid per-frame pathfinding stutter.
    line_preview: Option<(LineKey, Option<Vec<formation::Spot>>)>,
    queue_held: bool,
    append: bool,
    /// Left button press (x0, y0) and current (x, y), screen pixels.
    press: Option<(f32, f32, f32, f32)>,
    /// Right press position (pan vs click). Middle drags only pan.
    pan_from: Option<(f32, f32)>,
    middle_pan: bool,
    /// Points of a sword stroke drawn with the right button during a fight.
    combat_drag: Option<CombatDrag>,
}

impl Selection {
    fn cancel_drag(&mut self) {
        self.pan_from = None;
        self.middle_pan = false;
        self.combat_drag = None;
        self.line_start = None;
        self.line_drag = None;
        self.line_preview = None;
    }

    fn pick(&mut self, h: usize, add: bool) -> bool {
        if !add {
            self.heroes = vec![h];
        } else if let Some(i) = self.heroes.iter().position(|&x| x == h) {
            self.heroes.remove(i);
            return false;
        } else {
            self.heroes.push(h);
        }
        true
    }
}

fn non_empty_menu_text(sys: &TextSystem, idx: usize, fallback: &str) -> String {
    let s = menu_text(sys, idx).trim();
    if s.is_empty() { fallback.to_string() } else { s.to_string() }
}

fn draw_toast<T: RenderTarget>(ui: &mut Ui<T>, msg: &str) -> Result<()> {
    let font = ui.sys.font("MenuButtonEnabled");
    let tw = font.measure_line(msg);
    let w = (tw + 36).max(200) as f32;
    let x = (ui.view().0 as f32 - w) * 0.5;
    ui.panel(FRect::new(x, 22.0, w, (font.height as i32 + 16) as f32), (22, 18, 12, 230), (205, 168, 88, 240))?;
    ui.text(font, msg, (x + (w - tw as f32) * 0.5).round() as i32, 30).map(drop)
}

#[allow(clippy::too_many_arguments)]
fn draw_orders<T: sdl3::render::RenderTarget>(
    canvas: &mut Canvas<T>,
    scene: &Scene,
    cam: &Camera,
    sel: &Selection,
    links: bool,
    graph: bool,
    planned: &[Vec<(f32, f32)>],
    line_draw: Option<((f32, f32), (f32, f32), Option<&[formation::Spot]>)>,
    palette: ColorPalette,
) -> Result<()> {
    use rhviewer::nav::LinkKind;
    use sdl3::pixels::Color;
    use sdl3::render::{BlendMode, FPoint, FRect};
    let pt = |p: (f32, f32)| cam.to_screen(p.0, p.1);
    let line = |canvas: &mut Canvas<T>, a: (f32, f32), b: (f32, f32)| stroke(canvas, &[pt(a), pt(b)]);
    let Some(nav) = scene.nav.as_ref() else { return Ok(()) };
    canvas.set_blend_mode(BlendMode::None);
    if graph {
        for a in &nav.areas {
            canvas.set_draw_color(Color::RGB(70, 90, 140));
            for (u, v) in a.adj.iter().enumerate() {
                for &(w, _) in v.iter().filter(|&&(w, _)| w as usize > u) {
                    line(canvas, a.waypoints[u], a.waypoints[w as usize])?;
                }
            }
            canvas.set_draw_color(Color::RGB(150, 190, 255));
            for &w in &a.waypoints {
                let p = pt(w);
                canvas.fill_rect(FRect::new(p.x - 1.0, p.y - 1.0, 3.0, 3.0))?;
            }
            canvas.set_draw_color(Color::RGB(255, 120, 200));
            for (_, h) in &a.switch_holes {
                for i in 0..h.len() {
                    line(canvas, h[i], h[(i + 1) % h.len()])?;
                }
            }
        }
    }
    if links || graph {
        for l in &nav.links {
            canvas.set_draw_color(match l.kind {
                LinkKind::Door | LinkKind::BuildingDoor => Color::RGB(0, 230, 255),
                LinkKind::Lift { .. } => Color::RGB(255, 0, 255),
                LinkKind::Jump { .. } => Color::RGB(255, 160, 0),
            });
            line(canvas, l.a.pos, l.b.pos)?;
            let p = pt(l.b.pos);
            canvas.fill_rect(FRect::new(p.x - 2.0, p.y - 2.0, 4.0, 4.0))?;
        }
    }
    canvas.set_draw_color(Color::RGB(255, 255, 0));
    for p in planned {
        for w in p.windows(2) {
            line(canvas, w[0], w[1])?;
        }
        for &q in p {
            let s = pt(q);
            canvas.fill_rect(FRect::new(s.x - 2.0, s.y - 2.0, 5.0, 5.0))?;
        }
    }
    canvas.set_draw_color(palette.order_path());
    // Only the player's own: where a guard is heading is not his to know (the debug overlay shows all).
    for s in scene.sprites.iter().filter(|s| links || s.kind == rhviewer::scene::SpriteKind::Hero) {
        let Some(m) = s.motion.as_deref() else { continue };
        let rest = m.remaining_path();
        for w in rest.windows(2) {
            line(canvas, w[0], w[1])?;
        }
        if let Some(&end) = rest.last() {
            let e = pt(end);
            canvas.draw_rect(FRect::new(e.x - 3.0, e.y - 3.0, 7.0, 7.0))?;
        }
    }
    // Selection: ellipse under the feet, never smaller than `Camera::marker_scale` and doubled
    // into a 2-px ring when zoomed out, so it reads from afar [eng].
    for &i in &sel.heroes {
        let f = scene.sprites[i].pos;
        let c = pt((f.0 as f32, f.1 as f32));
        let ms = cam.marker_scale();
        for grow in if ms > cam.zoom { &[0.0, 1.0][..] } else { &[0.0][..] } {
            draw_ellipse(canvas, c, 14.0 * ms + grow, 7.0 * ms + grow)?;
        }
    }
    if let Some((a, b, spots)) = line_draw {
        if let Some(spots) = spots {
            for &(h, _, p) in spots {
                line(canvas, scene.feet_of(h), p)?;
                draw_ellipse(canvas, pt(p), 9., 5.)?;
            }
        } else {
            canvas.set_draw_color(palette.invalid_line());
        }
        line(canvas, a, b)?;
    } else if let Some((x0, y0, x1, y1)) = sel.press
        && ((x1 - x0).abs() > 4.0 || (y1 - y0).abs() > 4.0)
    {
        canvas.draw_rect(FRect::new(x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs()))?;
    }
    if let Some(drag) = sel.combat_drag.as_ref()
        && drag.points.len() >= 2
    {
        canvas.set_blend_mode(BlendMode::Blend);
        let pts: Vec<FPoint> = drag.points.iter().map(|&(px, py)| FPoint::new(px, py)).collect();
        canvas.set_draw_color(Color::RGBA(246, 214, 102, 210));
        stroke(canvas, pts.as_slice())?;
        let glow: Vec<FPoint> = drag.points.iter().map(|&(px, py)| FPoint::new(px + 1.0, py + 1.0)).collect();
        canvas.set_draw_color(Color::RGBA(255, 245, 200, 140));
        stroke(canvas, glow.as_slice())?;
    }
    Ok(())
}

fn draw_ellipse<T: RenderTarget>(canvas: &mut Canvas<T>, c: sdl3::render::FPoint, rx: f32, ry: f32) -> Result<()> {
    let pts: Vec<sdl3::render::FPoint> = (0..=24)
        .map(|k| {
            let a = k as f32 / 24.0 * std::f32::consts::TAU;
            sdl3::render::FPoint::new(c.x + rx * a.cos(), c.y + ry * a.sin())
        })
        .collect();
    stroke(canvas, pts.as_slice())?;
    Ok(())
}

/// The arc of a throw: a 2 px dot every 7 px (`FUN_004b6a80`), green, or pink when the net would catch nobody
/// (`0x4d7ea6`, `0x4d7ed8`) [bin]. Colour-blind mode swaps to sky blue vs orange `×` marks [eng].
fn draw_throw_arc<T: RenderTarget>(
    canvas: &mut Canvas<T>,
    cam: &Camera,
    arc: &rhviewer::actions::ThrowPreview,
    palette: ColorPalette,
) -> Result<()> {
    let cb_warn = palette.is_colorblind() && arc.warn;
    let step = if cb_warn { 11.0 } else { 7.0 };
    let (r, g, b) = palette.throw_arc(arc.warn);
    canvas.set_draw_color(sdl3::pixels::Color::RGB(r, g, b));
    let size = (2.0 * cam.zoom).round().max(2.0);
    let mut left = step;
    for w in arc.path.windows(2) {
        let d = (w[1].0 - w[0].0, w[1].1 - w[0].1, w[1].2 - w[0].2);
        let len = (d.0 * d.0 + d.1 * d.1 + d.2 * d.2).sqrt();
        while left <= len {
            let t = left / len;
            let p = cam.to_screen(w[0].0 + d.0 * t, w[0].1 + d.1 * t - (w[0].2 + d.2 * t));
            if cb_warn {
                accessibility::draw_cross(canvas, p.x, p.y, (size * 1.1).max(3.0))?;
            } else {
                canvas.fill_rect(sdl3::render::FRect::new(p.x - size / 2.0, p.y - size / 2.0, size, size))?;
            }
            left += step;
        }
        left -= len;
    }
    Ok(())
}

/// Walk-up preview of an armed bow over a character out of range ([`game::shoot_walk_preview`])
/// **[eng]**: the shooter's bow range on the floor of the target as a dashed amber ellipse
/// ([`Scene::bow_circle`]; `y` radius = range / 1.33), a dashed amber line from the shooter's feet to the
/// estimated stop with a ring there, and a thin green line from the stop to the target (the
/// shot). Lines double to 2 px when zoomed out ([`Camera::marker_scale`] above the zoom).
fn draw_shoot_walk_preview<T: RenderTarget>(
    canvas: &mut Canvas<T>,
    scene: &Scene,
    cam: &Camera,
    (h, v, stop): (usize, usize, (f32, f32)),
    palette: ColorPalette,
) -> Result<()> {
    use sdl3::pixels::Color;
    use sdl3::render::FPoint;
    let ms = cam.marker_scale();
    let thick = ms > cam.zoom;
    let feet = scene.feet_of(h);
    let (a, b, t) = (cam.to_screen(feet.0, feet.1), cam.to_screen(stop.0, stop.1), {
        let f = scene.feet_of(v);
        cam.to_screen(f.0, f.1)
    });
    let (middle, range) = scene.bow_circle(h, v);
    let o = cam.to_screen(middle.0, middle.1);
    let (rx, ry) = (range * cam.zoom, range / rhviewer::actions::THROW_Y_STRETCH * cam.zoom);
    canvas.set_blend_mode(sdl3::render::BlendMode::Blend);
    // Range ellipse: 72 arcs, every other one drawn, 2 px light over a dark shadow.
    let n = 72;
    for k in (0..n).step_by(2) {
        let p = |k: usize, d: f32| {
            let ang = k as f32 / n as f32 * std::f32::consts::TAU;
            FPoint::new(o.x + rx * ang.cos(), o.y + ry * ang.sin() + d)
        };
        canvas.set_draw_color(Color::RGBA(30, 18, 0, 140));
        stroke(canvas, &[p(k, 2.0), p(k + 1, 2.0)])?;
        canvas.set_draw_color(Color::RGBA(255, 210, 100, 200));
        stroke(canvas, &[p(k, 0.0), p(k + 1, 0.0)])?;
        stroke(canvas, &[p(k, 1.0), p(k + 1, 1.0)])?;
    }
    // Walk: dashes of 9 px every 15 px, with a dark outline so it reads on bright ground.
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = dx.hypot(dy);
    if len > 1.0 {
        let (ux, uy) = (dx / len, dy / len);
        let mut s0 = 0.0;
        while s0 < len {
            let s1 = (s0 + 9.0).min(len);
            let (p0, p1) = (FPoint::new(a.x + ux * s0, a.y + uy * s0), FPoint::new(a.x + ux * s1, a.y + uy * s1));
            canvas.set_draw_color(Color::RGBA(40, 25, 0, 150));
            stroke(canvas, &[FPoint::new(p0.x + 1.0, p0.y + 1.0), FPoint::new(p1.x + 1.0, p1.y + 1.0)])?;
            canvas.set_draw_color(Color::RGBA(255, 200, 80, 230));
            stroke(canvas, &[p0, p1])?;
            if thick {
                stroke(canvas, &[FPoint::new(p0.x, p0.y - 1.0), FPoint::new(p1.x, p1.y - 1.0)])?;
            }
            s0 += 15.0;
        }
    }
    canvas.set_draw_color(Color::RGBA(255, 200, 80, 230));
    for grow in if thick { &[0.0, 1.0][..] } else { &[0.0][..] } {
        draw_ellipse(canvas, b, 10.0 * ms + grow, 5.0 * ms + grow)?;
    }
    canvas.set_draw_color(palette.bow_shot_line());
    stroke(canvas, &[b, t])?;
    Ok(())
}

/// Hover ring under the character the cursor picks while zoomed out **[eng]**: far away the
/// minimum pick size ([`game::near_pick`]) can choose a character the pointer is only near, so
/// the ring shows which one a click would act on (red: hostile, white: anyone else).
fn draw_hover_ring<T: RenderTarget>(
    canvas: &mut Canvas<T>,
    scene: &Scene,
    cam: &Camera,
    picked: Option<usize>,
    palette: ColorPalette,
) -> Result<()> {
    let Some(i) = picked else { return Ok(()) };
    let f = scene.feet_of(i);
    let c = cam.to_screen(f.0, f.1);
    let ms = cam.marker_scale();
    let hostile = scene.is_hostile_npc(i);
    canvas.set_blend_mode(sdl3::render::BlendMode::Blend);
    canvas.set_draw_color(palette.hover_ring(hostile));
    draw_ellipse(canvas, c, 17.0 * ms, 8.5 * ms)?;
    if palette.is_colorblind() && hostile {
        draw_ellipse(canvas, c, 20.0 * ms, 10.0 * ms)?;
    }
    Ok(())
}

/// Arrows at the edge of the view pointing at selected heroes who are off screen **[eng]**
/// (useful zoomed in, or with the team spread out). `bottom` = pixels at the bottom covered by
/// the HUD tray. Each arrow is a small green triangle on the line from the view centre to the
/// hero, kept 16 px inside the visible area.
fn draw_offscreen_hero_arrows<T: RenderTarget>(
    canvas: &mut Canvas<T>,
    scene: &Scene,
    cam: &Camera,
    heroes: &[usize],
    view: (u32, u32),
    bottom: f32,
    palette: ColorPalette,
) -> Result<()> {
    use sdl3::pixels::FColor;
    use sdl3::render::{FPoint, Vertex, VertexIndices};
    let (vw, vh) = (view.0 as f32, (view.1 as f32 - bottom).max(64.0));
    let (cx, cy) = (vw / 2.0, vh / 2.0);
    let inset = 16.0;
    let (ar, ag, ab) = palette.offscreen_arrow();
    canvas.set_blend_mode(sdl3::render::BlendMode::Blend);
    for &h in heroes {
        let Some(s) = scene.sprites.get(h) else { continue };
        if s.hidden {
            continue;
        }
        let f = scene.feet_of(h);
        let p = cam.to_screen(f.0, f.1 - 20.0);
        if p.x >= 0.0 && p.x <= vw && p.y >= 0.0 && p.y <= vh {
            continue;
        }
        let Some((tip, dir)) = edge_arrow((p.x, p.y), (cx, cy), (vw, vh), inset) else { continue };
        let side = (-dir.1, dir.0);
        let (len, half) = (14.0, 8.0);
        let base = (tip.0 - dir.0 * len, tip.1 - dir.1 * len);
        let col = |a: f32| FColor { r: ar, g: ag, b: ab, a };
        let vtx = |x: f32, y: f32, a: f32| Vertex { position: FPoint::new(x, y), color: col(a), tex_coord: FPoint::new(0.0, 0.0) };
        let tri = [
            vtx(tip.0, tip.1, 0.95),
            vtx(base.0 + side.0 * half, base.1 + side.1 * half, 0.85),
            vtx(base.0 - side.0 * half, base.1 - side.1 * half, 0.85),
        ];
        canvas.render_geometry(&tri, None, VertexIndices::Sequential)?;
    }
    Ok(())
}

/// Where an off-screen pointer arrow goes: the point where the ray from the view centre `c` to the
/// off-screen point `p` leaves the `view` rectangle shrunk by `inset`, and the ray's unit
/// direction. `None` when `p` is the centre.
fn edge_arrow(p: (f32, f32), c: (f32, f32), view: (f32, f32), inset: f32) -> Option<((f32, f32), (f32, f32))> {
    let (dx, dy) = (p.0 - c.0, p.1 - c.1);
    let len = dx.hypot(dy);
    if len < 1e-3 {
        return None;
    }
    let (hx, hy) = ((view.0 / 2.0 - inset).max(1.0), (view.1 / 2.0 - inset).max(1.0));
    let t = (hx / dx.abs().max(1e-6)).min(hy / dy.abs().max(1e-6)).min(1.0);
    Some(((c.0 + dx * t, c.1 + dy * t), (dx / len, dy / len)))
}

fn load_text(gd: &Gd, scene: &Scene) -> Option<TextSystem> {
    match TextSystem::load(gd) {
        Ok(mut t) => {
            t.set_mission(&scene.mission_name);
            Some(t)
        }
        Err(e) => {
            eprintln!("warning: text system: {e:#}");
            None
        }
    }
}

fn script_popup(id: i32) -> Popup {
    Popup { text_id: id.max(0) as u32, ..Popup::default() }
}

