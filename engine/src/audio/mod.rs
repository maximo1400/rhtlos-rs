//! Audio subsystem replacing FMOD 3: loading, `.fxg` SFX groups, `LOUD` level ambients,
//! 2D positional mixing, music streaming with crossfade, and SDL3 output.
//!
//! Primary entry point: [`Audio`].

pub mod barks;
pub mod decode;
pub mod mixer;
pub mod music;
pub mod spatial;
pub mod triggers;

pub use music::{
    MissionMusic, MusicMood, level_music_tracks, resolve_mission_music,
};

use crate::anim::TICK_MS;
use crate::formats::fxg::{FxgBank, FxgNode};
use crate::formats::loud::{SoundSource, SourceKind};
use crate::gamedata::{GameData, mode_dir};
use anyhow::{Context, Result};
use decode::{AudioBuffer, AudioCodec, decode_bytes, sniff_codec, write_wav_i16};
use mixer::{Mixer, OUTPUT_CHANNELS, OUTPUT_SAMPLE_RATE, PcmStreamHandle, VoiceId};
use sdl3::audio::{AudioCallback, AudioFormat, AudioSpec, AudioStream, AudioStreamWithCallback};
use spatial::{CULL_VOLUME_THRESHOLD, attenuate_2d, attenuate_2d_with_vols, bark_radii_for_zoom, sfx_radii_for_zoom};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Output frames rendered per 40 ms game tick (`44100 * 0.04 = 1764`).
pub const FRAMES_PER_TICK: usize = (OUTPUT_SAMPLE_RATE as usize * TICK_MS as usize) / 1000;

struct MixerCallback {
    mixer: Arc<Mutex<Mixer>>,
    scratch: Vec<f32>,
}

impl AudioCallback<f32> for MixerCallback {
    fn callback(&mut self, stream: &mut AudioStream, requested: i32) {
        if requested <= 0 {
            return;
        }
        let n = requested as usize;
        if self.scratch.len() != n {
            self.scratch.resize(n, 0.0);
        }
        if let Ok(mut mixer) = self.mixer.lock() {
            mixer.render(&mut self.scratch);
        } else {
            self.scratch.fill(0.0);
        }
        let _ = stream.put_data_f32(&self.scratch);
    }
}

/// A playing stream that is safe to drop. The `sdl3` crate frees the callback before it destroys the stream, so SDL's
/// audio thread could still run it (abort at exit). Clearing the callback first takes the stream's lock: it waits for a
/// running callback and no later one starts.
struct PlaybackStream<CB>(AudioStreamWithCallback<CB>);

impl<CB> Drop for PlaybackStream<CB> {
    fn drop(&mut self) {
        unsafe { sdl3::sys::audio::SDL_SetAudioStreamGetCallback(self.0.raw(), None, std::ptr::null_mut()) };
    }
}

struct LevelSourceRuntime {
    source: SoundSource,
    initial_active: bool,
    in_mode: bool,
    destroyed: bool,
    buffer: Option<Arc<AudioBuffer>>,
    voice: Option<VoiceId>,
    next_tick: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct RenderStats {
    pub frames: usize,
    pub sample_rate: u32,
    pub peak: f32,
    pub rms: f32,
}

/// Melee weapon material class for hard-coded clash/impact WAV lookup (`Game.exe` `0x6b8100`, `0x6b793c`) **[obs]**.
/// Values come from `profile.cpf` (`ProfileEntry::weapon_class`) [bin]; the material names below only
/// gloss the WAV suffixes (e.g. Robin is class 0 `wo`, Guard A halberdiers class 3 `sw`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeaponKind {
    /// Wood (quarterstaff, club, bow) — `"wo"`.
    Wood = 0,
    /// Steel polearm (halberd, spear) — `"st"`.
    Steel = 1,
    /// Short iron/dagger/mace — `"ci"`.
    Club = 2,
    /// Sword — `"sw"`.
    Sword = 3,
}

/// Armor class for hard-coded weapon-vs-armor impact WAV lookup (`Game.exe` `0x6b8128`, `0x6b797c`) **[obs]**.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArmorKind {
    /// Leather / cloth — `"lt"`.
    Leather = 0,
    /// Chainmail — `"cm"`.
    Chainmail = 1,
    /// Plate armor — `"pl"`.
    Plate = 2,
}

/// 10 symmetric weapon-vs-weapon suffixes from `Game.exe` `0x6b8100` **[obs]**.
const WEAPON_CLASH_PAIRS: [&str; 10] = [
    "wowo", "wost", "woci", "wosw", "stst", "stci", "stsw", "cici", "cisw", "swsw",
];

/// Symmetric 4×4 pair index matrix from `Game.exe` `0x6b793c` **[obs]**.
const WEAPON_PAIR_MATRIX: [[usize; 4]; 4] = [
    [0, 1, 2, 3],
    [1, 4, 5, 6],
    [2, 5, 7, 8],
    [3, 6, 8, 9],
];

/// 12 weapon-vs-armor suffixes from `Game.exe` `0x6b8128` **[obs]**.
const ARMOR_IMPACT_PAIRS: [&str; 12] = [
    "wolt", "wocm", "wopl", "stlt", "stcm", "stpl", "cilt", "cicm", "cipl", "swlt", "swcm", "swpl",
];

pub struct Audio {
    gd: GameData,
    mixer: Arc<Mutex<Mixer>>,
    _sdl_stream: Option<PlaybackStream<MixerCallback>>,
    fxg_game: FxgBank,
    fxg_menu: FxgBank,
    barks: Option<barks::Barks>,
    cache: HashMap<PathBuf, Arc<AudioBuffer>>,
    level_sources: Vec<LevelSourceRuntime>,
    current_music: Option<String>,
    camera_center: (f32, f32),
    camera_zoom: f32,
    /// `RHSoundConfig+0x08` comments frequency (`0..=9`); `9` allows all PC comments.
    comments_frequency: u8,
    rng_state: u64,
    sound_scene: SoundScene,
    jingle: Option<VoiceId>,
}

/// Jingles by their index in Game.exe's table (`0x6b79ac`) [bin].
pub mod jingle {
    pub const REINFORCEMENT: u8 = 0;
    pub const WON: u8 = 1;
    pub const LOST: u8 = 2;
    pub const MONEY: u8 = 3;
    /// A QuickAction was asked for and none could start.
    pub const NO_QUICK_ACTION: u8 = 4;
    pub const CLOVER: u8 = 7;
}

/// What the player is at, for [`Audio::set_scene`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SoundScene {
    #[default]
    Mission,
    Menu,
    Movie,
}

impl LevelSourceRuntime {
    fn play_loop(&mut self, mixer: &mut Mixer, gain: f32, pan: f32) -> Option<VoiceId> {
        if let Some(id) = self.voice.filter(|&id| mixer.is_voice_playing(id)) {
            mixer.set_voice_params(id, gain, pan);
            Some(id)
        } else {
            let id = mixer.play_buffer(self.buffer.clone()?, gain, pan, true);
            self.voice = Some(id);
            Some(id)
        }
    }
}

impl Audio {
    pub fn new(gd: &GameData) -> Result<Self> {
        let sdl = sdl3::init().map_err(|e| anyhow::anyhow!("SDL init failed: {e}"))?;
        Self::with_sdl(&sdl, gd)
    }

    pub fn with_sdl(sdl: &sdl3::Sdl, gd: &GameData) -> Result<Self> {
        let mut this = Self::new_offline(gd)?;
        let audio_sub = sdl.audio().map_err(|e| anyhow::anyhow!("SDL audio init failed: {e}"))?;
        let spec = AudioSpec::new(
            Some(OUTPUT_SAMPLE_RATE as i32),
            Some(OUTPUT_CHANNELS as i32),
            Some(AudioFormat::f32_sys()),
        );
        let cb = MixerCallback {
            mixer: Arc::clone(&this.mixer),
            scratch: vec![0.0; 2048],
        };
        let stream = audio_sub
            .open_playback_stream(&spec, cb)
            .map(PlaybackStream)
            .map_err(|e| anyhow::anyhow!("open SDL audio stream failed: {e}"))?;
        stream
            .0
            .resume()
            .map_err(|e| anyhow::anyhow!("resume SDL audio stream failed: {e}"))?;
        this._sdl_stream = Some(stream);
        Ok(this)
    }

    pub fn new_offline(gd: &GameData) -> Result<Self> {
        let fxg_game = FxgBank::parse(&gd.read(&["DATA", "Sounds", "Robin Hood.fxg"])?)?;
        let fxg_menu = FxgBank::parse(&gd.read(&["DATA", "Sounds", "Menu", "menu.fxg"])?)?;
        let barks = match barks::Barks::load(gd) {
            Ok(b) => Some(b),
            Err(e) => {
                eprintln!("warning: barks disabled: {e:#}");
                None
            }
        };
        Ok(Audio {
            gd: gd.clone(),
            mixer: Arc::new(Mutex::new(Mixer::new())),
            _sdl_stream: None,
            fxg_game,
            fxg_menu,
            barks,
            cache: HashMap::new(),
            level_sources: Vec::new(),
            current_music: None,
            camera_center: (0.0, 0.0),
            camera_zoom: 1.0,
            comments_frequency: 9,
            rng_state: 0x9E37_79B9_7F4A_7C15,
            sound_scene: SoundScene::Mission,
            jingle: None,
        })
    }

    pub fn game_fxg(&self) -> &FxgBank {
        &self.fxg_game
    }

    pub fn menu_fxg(&self) -> &FxgBank {
        &self.fxg_menu
    }

    pub fn barks(&self) -> Option<&barks::Barks> {
        self.barks.as_ref()
    }

    pub fn camera_center(&self) -> (f32, f32) {
        self.camera_center
    }

    pub fn set_camera_center(&mut self, center: (f32, f32)) {
        self.camera_center = center;
    }

    pub fn camera_zoom(&self) -> f32 {
        self.camera_zoom
    }

    pub fn set_camera_zoom(&mut self, zoom: f32) {
        self.camera_zoom = zoom.clamp(0.25, 4.0);
    }

    pub fn set_seed(&mut self, seed: u64) {
        self.rng_state = if seed == 0 { 1 } else { seed };
    }

    fn next_rand(&mut self) -> u64 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    fn rand_range(&mut self, min: u64, max: u64) -> u64 {
        if max <= min {
            min
        } else {
            min + (self.next_rand() % (max - min + 1))
        }
    }

    pub fn set_sfx_volume(&self, vol: f32) {
        if let Ok(mut m) = self.mixer.lock() {
            m.sfx_volume = vol.clamp(0.0, 2.0);
        }
    }

    pub fn set_music_volume(&self, vol: f32) {
        if let Ok(mut m) = self.mixer.lock() {
            m.music_volume = vol.clamp(0.0, 2.0);
        }
    }

    pub fn set_dialogue_volume(&self, vol: f32) {
        if let Ok(mut m) = self.mixer.lock() {
            m.dialogue_volume = vol.clamp(0.0, 2.0);
        }
    }

    pub fn dialogue_volume(&self) -> f32 {
        self.mixer.lock().map_or(1.0, |m| m.dialogue_volume)
    }

    pub fn set_comments_volume(&self, vol: f32) {
        if let Ok(mut m) = self.mixer.lock() {
            m.comments_volume = vol.clamp(0.0, 2.0);
        }
    }

    pub fn comments_volume(&self) -> f32 {
        self.mixer.lock().map_or(1.0, |m| m.comments_volume)
    }

    /// Duck the FX, Music and Comments buses to `0.3x` while a dialogue menu (`RHMenuDialogue`) is
    /// open. Retail sets the flag in the menu's constructor (`FUN_0052a6e0` → `FUN_005a99b0`) and
    /// clears it in its destructor (`FUN_0052a830` → `FUN_005a99c0`); `ApplyVolumes` (`0x5a7660`)
    /// rewrites the bus gains immediately, with no ramp **[obs]**.
    pub fn set_dialogue_ducking(&self, on: bool) {
        if let Ok(mut m) = self.mixer.lock() {
            m.dialogue_duck = on;
        }
    }

    pub fn dialogue_ducking(&self) -> bool {
        self.mixer.lock().is_ok_and(|m| m.dialogue_duck)
    }

    /// Set PC comments frequency (`0..=9`, `Game.exe` `RHSoundConfig+0x08` / `0x49c029`) **[obs]**.
    pub fn set_comments_frequency(&mut self, freq: u8) {
        self.comments_frequency = freq.min(9);
    }

    pub fn comments_frequency(&self) -> u8 {
        self.comments_frequency
    }

    pub fn active_voices(&self) -> usize {
        self.mixer.lock().map_or(0, |m| m.active_voice_count())
    }

    pub fn load_buffer(&mut self, path: &Path) -> Result<Arc<AudioBuffer>> {
        if let Some(buf) = self.cache.get(path) {
            return Ok(Arc::clone(buf));
        }
        let buf = Arc::new(decode::decode_file(path)?);
        self.cache.insert(path.to_path_buf(), Arc::clone(&buf));
        Ok(buf)
    }

    fn resolve_sound_path(&self, filename: &str) -> Option<PathBuf> {
        let rel: Vec<&str> = filename.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
        let mut data_parts = vec!["DATA", "Sounds"];
        data_parts.extend_from_slice(&rel);
        if let Some(p) = self.gd.find(&data_parts) {
            return Some(p);
        }
        let mut overlay_parts = vec![self.gd.lang(), "data", "Sounds"];
        overlay_parts.extend_from_slice(&rel);
        self.gd.find(&overlay_parts)
    }

    /// Pick a sample from `fxg_game` honoring type-1 `.fxg` `param` silence slots
    /// (`Game.exe` `0x5ae40b..0x5ae43c`: rolls `0..(children + param)`, returning `Ok(None)` on silence) **[obs]**.
    fn pick_fxg_filename(&mut self, id: u32, material: Option<usize>) -> Option<String> {
        let mut r = self.next_rand();
        let Some(mut cur) = self.fxg_game.node(id) else {
            let fx = format!("fx_{id:04}.wav");
            return Some(if self.resolve_sound_path(&fx).is_some() {
                fx
            } else {
                format!("snd_{id:03}.wav")
            });
        };
        if let Some(mat) = material
            && let FxgNode::Group(g) = cur
            && g.kind == 0
            && !g.children.is_empty()
        {
            cur = &g.children[mat.min(g.children.len() - 1)];
        }
        loop {
            match cur {
                FxgNode::Sample(s) => return Some(s.filename()),
                FxgNode::Group(g) => {
                    if g.children.is_empty() {
                        return None;
                    }
                    let silence = if g.kind == 1 { g.param as usize } else { 0 };
                    let total = g.children.len() + silence;
                    let idx = (r as usize) % total;
                    if idx >= g.children.len() {
                        return None;
                    }
                    r = r.wrapping_mul(6364136223846793005).wrapping_add(1);
                    cur = &g.children[idx];
                }
            }
        }
    }

    pub fn play_sfx(&mut self, id: u32, pos: Option<(f32, f32)>) -> Result<Option<VoiceId>> {
        let Some(filename) = self.pick_fxg_filename(id, None) else {
            return Ok(None);
        };
        self.play_named_sfx(&filename, pos, 1.0)
    }

    pub fn play_sfx_material(
        &mut self,
        id: u32,
        material: usize,
        pos: Option<(f32, f32)>,
    ) -> Result<Option<VoiceId>> {
        let Some(filename) = self.pick_fxg_filename(id, Some(material)) else {
            return Ok(None);
        };
        self.play_named_sfx(&filename, pos, 1.0)
    }

    /// Play sample `child` of a `menu.fxg` group: the groups are type 0, so the widget names the child.
    pub fn play_menu_sfx(&mut self, group: u32, child: usize) -> Result<Option<VoiceId>> {
        let Some(sample) = self.fxg_menu.child(group, child) else {
            return Ok(None);
        };
        let path = self.gd.require(&["DATA", "Sounds", "Menu", &sample.filename()])?;
        let vid = self.play_file(&path, 1.0, 0.0, false)?;
        Ok(Some(vid))
    }

    /// Which sounds are heard (`0x5a7b40`) [bin]: a menu pauses the mission's and loops `Menu.wav`, a movie
    /// pauses everything, and back in the mission its sounds go on where they were.
    pub fn set_scene(&mut self, to: SoundScene) {
        if std::mem::replace(&mut self.sound_scene, to) == to {
            return;
        }
        let path = self.resolve_music_path("Menu");
        let Ok(mut m) = self.mixer.lock() else { return };
        match to {
            SoundScene::Mission => {
                m.stop_menu_track();
                m.hold_all(false);
            }
            SoundScene::Movie => m.hold_all(true),
            SoundScene::Menu => {
                m.hold_all(true);
                if !m.hold_menu_track(false) {
                    let track = path.and_then(|p| m.play_menu_track(Arc::new(std::fs::read(p)?)));
                    if let Err(e) = track {
                        eprintln!("warning: menu music: {e:#}");
                    }
                }
            }
        }
    }

    /// Sounds paused in a mission that is left never come back.
    pub fn forget_paused(&mut self) {
        if let Ok(mut m) = self.mixer.lock() {
            m.drop_held();
        }
    }

    /// `FUN_005a88e0(index)`: `Jingle_01.wav` is index 0. It cuts the jingle before it; those of a won (1) and a
    /// lost (2) mission also stop the music [bin].
    pub fn play_jingle(&mut self, index: u8) -> Result<VoiceId> {
        let filename = format!("jingle_{:02}.wav", index + 1);
        let path = self
            .resolve_sound_path(&filename)
            .with_context(|| format!("jingle file {filename:?} not found"))?;
        if let Some(before) = self.jingle.take() {
            self.stop_voice(before);
        }
        if matches!(index, 1 | 2) {
            self.stop_music(0.0);
        }
        let gain = if index == jingle::MONEY { 0.32 } else { 1.0 };
        let voice = self.play_file(&path, gain, 0.0, false)?;
        self.jingle = Some(voice);
        Ok(voice)
    }

    fn play_named_sfx(
        &mut self,
        filename: &str,
        pos: Option<(f32, f32)>,
        volume: f32,
    ) -> Result<Option<VoiceId>> {
        let (gain, pan) = match pos {
            Some(p) => {
                let (r0, r1) = sfx_radii_for_zoom(self.camera_zoom);
                let sp = attenuate_2d(self.camera_center, p, r0, r1);
                if sp.gain < CULL_VOLUME_THRESHOLD {
                    return Ok(None);
                }
                (volume * sp.gain, sp.pan)
            }
            None => (volume, 0.0),
        };
        let path = self
            .resolve_sound_path(filename)
            .with_context(|| format!("sound file {filename:?} not found"))?;
        let vid = self.play_file(&path, gain, pan, false)?;
        Ok(Some(vid))
    }

    pub fn play_file(&mut self, path: &Path, volume: f32, pan: f32, looping: bool) -> Result<VoiceId> {
        let buf = self.load_buffer(path)?;
        let mut m = self.mixer.lock().map_err(|_| anyhow::anyhow!("mixer poisoned"))?;
        Ok(m.play_buffer(buf, volume, pan, looping))
    }

    pub fn play_dialogue_file(&mut self, path: &Path, volume: f32, pan: f32) -> Result<VoiceId> {
        let buf = self.load_buffer(path)?;
        let mut m = self.mixer.lock().map_err(|_| anyhow::anyhow!("mixer poisoned"))?;
        Ok(m.play_dialogue_buffer(buf, volume, pan, false))
    }

    /// Play any audio file by path on disk on the comments/barks bus (`Game.exe` type 5, `RHSoundConfig+0x06`) **[obs]**.
    pub fn play_comment_file(&mut self, path: &Path, volume: f32, pan: f32) -> Result<VoiceId> {
        let buf = self.load_buffer(path)?;
        let mut m = self.mixer.lock().map_err(|_| anyhow::anyhow!("mixer poisoned"))?;
        Ok(m.play_comment_buffer(buf, volume, pan, false))
    }

    pub fn play_comment_2d(
        &mut self,
        path: &Path,
        pos: Option<(f32, f32)>,
        volume: f32,
    ) -> Result<Option<VoiceId>> {
        let (gain, pan) = match pos {
            Some(p) => {
                let (r0, r1) = bark_radii_for_zoom(self.camera_zoom);
                let sp = attenuate_2d(self.camera_center, p, r0, r1);
                if sp.gain < CULL_VOLUME_THRESHOLD {
                    return Ok(None);
                }
                (volume * sp.gain, sp.pan)
            }
            None => (volume, 0.0),
        };
        let vid = self.play_comment_file(path, gain, pan)?;
        Ok(Some(vid))
    }

    pub fn is_audible(&self, pos: (f32, f32)) -> bool {
        let (r0, r1) = sfx_radii_for_zoom(self.camera_zoom);
        attenuate_2d(self.camera_center, pos, r0, r1).gain >= CULL_VOLUME_THRESHOLD
    }

    /// Check whether map point `pos` is within audible 2D bark/comment range of `camera_center` (`Game.exe` `0x5b2f30`) **[obs]**.
    pub fn is_bark_audible(&self, pos: (f32, f32)) -> bool {
        let (r0, r1) = bark_radii_for_zoom(self.camera_zoom);
        attenuate_2d(self.camera_center, pos, r0, r1).gain >= CULL_VOLUME_THRESHOLD
    }

    pub fn play_bark(
        &mut self,
        actor_code: &str,
        situation: usize,
        pos: Option<(f32, f32)>,
    ) -> Result<Option<VoiceId>> {
        let Some(path) = self.barks.as_ref().and_then(|b| b.pick(actor_code, situation)) else {
            return Ok(None);
        };
        self.play_comment_2d(&path, pos, 1.0)
    }

    /// Play an actor bark using `Game.exe`'s global NPC ID (`0..119`) or PC ID (`0..31`) through
    /// the comments bus.
    pub fn play_bark_global(
        &mut self,
        actor_code: &str,
        global_situation: usize,
        pos: Option<(f32, f32)>,
    ) -> Result<Option<VoiceId>> {
        let Some(path) = self
            .barks
            .as_ref()
            .and_then(|b| b.pick_global(actor_code, global_situation))
        else {
            return Ok(None);
        };
        self.play_comment_2d(&path, pos, 1.0)
    }

    /// Length of the bark [`Self::play_bark_global`] would play.
    pub fn bark_secs(&mut self, actor_code: &str, global_situation: usize) -> Option<f64> {
        let path = self.barks.as_ref()?.pick_global(actor_code, global_situation)?;
        self.load_buffer(&path).ok().map(|b| b.duration_secs())
    }

    pub fn resolve_dialogue_path(&self, rel_or_name: &str) -> Option<PathBuf> {
        let parts: Vec<&str> = rel_or_name.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
        if parts.is_empty() {
            return None;
        }
        let has_dir = parts.len() > 1;
        for root in [&[self.gd.lang(), "data", "Text"][..], &["DATA", "Text"][..]] {
            let mut full: Vec<&str> = root.to_vec();
            if !has_dir {
                full.push("Dialogues");
            }
            full.extend_from_slice(&parts);
            if let Some(p) = self.gd.find(&full) {
                return Some(p);
            }
        }
        // Fallback: scan language overlay directories (`<lcid>/data/Text/Dialogues/`).
        let filename = *parts.last()?;
        if let Ok(entries) = std::fs::read_dir(&self.gd.root) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    for sub in ["data", "DATA"] {
                        let candidate = p.join(sub).join("Text").join("Dialogues").join(filename);
                        if candidate.is_file() {
                            return Some(candidate);
                        }
                    }
                }
            }
        }
        None
    }

    pub fn play_dialog_wav(&mut self, rel_or_name: &str) -> Result<Option<VoiceId>> {
        let Some(path) = self.resolve_dialogue_path(rel_or_name) else {
            return Ok(None);
        };
        let vid = self.play_dialogue_file(&path, 1.0, 0.0)?;
        Ok(Some(vid))
    }

    /// Play a hard-coded melee weapon-vs-weapon clash / parry WAV (`Game.exe` `0x5a8220` / `0x6b8100`) **[obs]**.
    ///
    /// `kind`: `0` = swing/clash (`ssw`), `1` = light parry (`slp`), `2` = heavy parry (`shp`).
    pub fn play_weapon_clash(
        &mut self,
        kind: u8,
        weapon_a: WeaponKind,
        weapon_b: WeaponKind,
        pos: Option<(f32, f32)>,
    ) -> Result<Option<VoiceId>> {
        let prefix = match kind {
            0 => "ssw",
            1 => "slp",
            _ => "shp",
        };
        let variant = (self.next_rand() % 2) + 1;
        let pair_idx = WEAPON_PAIR_MATRIX[weapon_a as usize][weapon_b as usize];
        let pair = WEAPON_CLASH_PAIRS[pair_idx];
        let filename = format!("{prefix}{variant}{pair}.wav");
        self.play_named_sfx(&filename, pos, 1.0)
    }

    /// Play a hard-coded weapon-vs-armor impact WAV (`Game.exe` `0x5a8330` / `0x6b8128`) **[obs]**.
    pub fn play_armor_impact(
        &mut self,
        heavy: bool,
        weapon: WeaponKind,
        armor: ArmorKind,
        pos: Option<(f32, f32)>,
    ) -> Result<Option<VoiceId>> {
        let prefix = if heavy { "iha_" } else { "ila_" };
        let pair = ARMOR_IMPACT_PAIRS[(weapon as usize) * 3 + (armor as usize)];
        let filename = format!("{prefix}{pair}.wav");
        self.play_named_sfx(&filename, pos, 1.0)
    }

    pub fn play_sfx_scaled(
        &mut self,
        id: u32,
        pos: Option<(f32, f32)>,
        volume: f32,
    ) -> Result<Option<VoiceId>> {
        let Some(filename) = self.pick_fxg_filename(id, None) else {
            return Ok(None);
        };
        self.play_named_sfx(&filename, pos, volume)
    }

    pub fn play_music(&mut self, name: &str) -> Result<VoiceId> {
        self.play_music_with_crossfade(name, 1.5, true)
    }

    pub fn play_music_with_crossfade(
        &mut self,
        name: &str,
        crossfade_secs: f32,
        looping: bool,
    ) -> Result<VoiceId> {
        self.play_music_at(name, 0.0, crossfade_secs, looping)
    }

    pub fn play_music_at(
        &mut self,
        name: &str,
        start_secs: f64,
        crossfade_secs: f32,
        looping: bool,
    ) -> Result<VoiceId> {
        let path = self.resolve_music_path(name)?;
        let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let mut m = self.mixer.lock().map_err(|_| anyhow::anyhow!("mixer poisoned"))?;
        let vid = match sniff_codec(&bytes) {
            Some(AudioCodec::OggVorbis) => {
                m.play_music_ogg_at(Arc::new(bytes), start_secs, crossfade_secs, looping)?
            }
            _ => {
                let buf = Arc::new(decode_bytes(&bytes)?);
                m.play_music_buffer_at(buf, start_secs, crossfade_secs, looping)
            }
        };
        drop(m);
        self.current_music = Some(name.to_string());
        Ok(vid)
    }

    /// The track played out (it was not stopped).
    pub fn music_ended(&self) -> bool {
        self.current_music.is_some() && self.mixer.lock().is_ok_and(|m| !m.is_music_playing())
    }

    pub fn current_music(&self) -> Option<(&str, f64)> {
        let name = self.current_music.as_deref()?;
        let pos = self.mixer.lock().ok().and_then(|m| m.music_position_secs())?;
        Some((name, pos))
    }

    /// The music of a mission that starts, or goes on `at` seconds into a save's track; `MissionMusic` picks what
    /// follows it. A track that already plays there is left alone.
    pub fn resume_music(&mut self, name: &str, at: Option<f64>) -> Result<()> {
        let now = self.current_music().and_then(|(n, pos)| (n == name).then_some(pos));
        let at = at.filter(|&p| p > 0.0);
        if now.is_some_and(|now| at.is_none_or(|at| (now - at).abs() < 0.35)) {
            return Ok(());
        }
        self.play_music_at(name, at.unwrap_or(0.0), 0.0, false).map(drop)
    }

    pub fn stop_music(&mut self, fade_secs: f32) {
        self.current_music = None;
        if let Ok(mut m) = self.mixer.lock() {
            m.fade_out_music(fade_secs);
        }
    }

    pub fn play_pcm_stream(
        &self,
        sample_rate: u32,
        channels: u16,
        volume: f32,
    ) -> Result<(VoiceId, PcmStreamHandle)> {
        let mut m = self.mixer.lock().map_err(|_| anyhow::anyhow!("mixer poisoned"))?;
        m.play_pcm_stream(sample_rate, channels, volume)
    }

    pub fn stop_voice(&self, id: VoiceId) {
        if let Ok(mut m) = self.mixer.lock() {
            m.stop_voice(id);
        }
    }

    pub(crate) fn resolve_music_path(&self, name: &str) -> Result<PathBuf> {
        let p = Path::new(name);
        if p.is_file() {
            return Ok(p.to_path_buf());
        }
        let stem_or_file = if name.contains('.') {
            name.to_string()
        } else {
            format!("{name}.wav")
        };
        let parts: Vec<&str> = stem_or_file.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
        if let Some(found) = self.gd.find(&parts) {
            return Ok(found);
        }
        let mut mparts = vec!["DATA", "Musics"];
        mparts.extend_from_slice(&parts);
        self.gd.require(&mparts)
    }

    pub fn set_level_sources(&mut self, sources: &[SoundSource]) {
        self.set_level_sources_for_mode(sources, u32::MAX);
    }

    pub fn set_level_sources_for_mode(&mut self, sources: &[SoundSource], mode: u32) {
        if let Ok(mut m) = self.mixer.lock() {
            for rt in &self.level_sources {
                if let Some(vid) = rt.voice {
                    m.stop_voice(vid);
                }
            }
        }
        self.level_sources.clear();

        for src in sources {
            let in_mode = src.is_active_in_mode(mode);
            let buf = if in_mode || src.kind == SourceKind::Triggered {
                self.resolve_sound_path(&src.sound_filename())
                    .and_then(|p| self.load_buffer(&p).ok())
            } else {
                None
            };
            // Periodic sources start with an initial phase in [0, min.min(250)] ticks
            // so natural level ambience begins promptly without every source firing at tick 0.
            let next_tick = match src.kind {
                SourceKind::Periodic { min_ticks, max_ticks, .. } => {
                    let cap = (max_ticks as u64).min(150);
                    let lo = (min_ticks as u64).min(cap) / 4;
                    self.rand_range(lo, cap.max(lo))
                }
                _ => 0,
            };
            self.level_sources.push(LevelSourceRuntime {
                initial_active: src.active,
                in_mode,
                destroyed: false,
                source: src.clone(),
                buffer: buf,
                voice: None,
                next_tick,
            });
        }
    }

    /// `FUN_005b2ff0` type 1 [bin]: a positional source ramps from its inner volume at `min_radius`
    /// to its outer volume (`volume_extra[0]`) at `max_radius` and stays there; then the altitude
    /// factor `FUN_005b32e0` applies. The engine leaves out the altitude-0 factor (`0.5 · zoom`) that
    /// Game.exe applies to every positional SFX and bark, so LOUD gains are divided by it too
    /// **[eng: normalisation]**.
    fn source_gain_pan(source: &SoundSource, camera_center: (f32, f32), zoom: f32) -> Option<(f32, f32)> {
        let alt = crate::formats::loud::altitude_gain(1.0, source.unk_c, zoom)
            / crate::formats::loud::altitude_gain(1.0, 0, zoom);
        match &source.area {
            None => Some((alt, 0.0)),
            Some(area) => {
                let pt = area.closest_point(camera_center)?;
                let sp = attenuate_2d_with_vols(
                    camera_center,
                    pt,
                    area.min_radius as f32,
                    area.max_radius as f32,
                    source.outer_volume_scale(),
                    source.volume_scale(),
                );
                Some((sp.gain * alt, sp.pan))
            }
        }
    }

    pub fn play_level_source(&mut self, index: usize) -> Option<VoiceId> {
        let filename = {
            let rt = self.level_sources.get(index)?;
            if rt.destroyed {
                return None;
            }
            rt.buffer.is_none().then(|| rt.source.sound_filename())
        };
        if let Some(name) = filename {
            let buf = self.resolve_sound_path(&name).and_then(|p| self.load_buffer(&p).ok());
            if let Some(rt) = self.level_sources.get_mut(index) {
                rt.buffer = buf;
            }
        }
        let cam = self.camera_center;
        let rt = self.level_sources.get_mut(index)?;
        rt.source.active = true;
        rt.in_mode = true;
        let (gain, pan) = Self::source_gain_pan(&rt.source, cam, self.camera_zoom).unwrap_or((1.0, 0.0));
        let Ok(mut m) = self.mixer.lock() else { return None };
        match rt.source.kind {
            SourceKind::Triggered | SourceKind::Unknown(_) => {
                if let Some(old) = rt.voice.take() {
                    m.stop_voice(old);
                }
                if let Some(buf) = &rt.buffer {
                    let vid = m.play_buffer(Arc::clone(buf), gain, pan, false);
                    rt.voice = Some(vid);
                    Some(vid)
                } else {
                    None
                }
            }
            SourceKind::Looping if gain > 0.001 => rt.play_loop(&mut m, gain, pan),
            SourceKind::Looping => None,
            SourceKind::Periodic { min_ticks, max_ticks, .. } => {
                rt.next_tick = 0;
                if min_ticks == 0 && max_ticks == 0 && gain > 0.001 {
                    rt.play_loop(&mut m, gain, pan)
                } else {
                    rt.voice
                }
            }
        }
    }

    pub fn stop_level_source(&mut self, index: usize) {
        let Some(rt) = self.level_sources.get_mut(index) else { return };
        rt.source.active = false;
        if let Some(vid) = rt.voice.take()
            && let Ok(mut m) = self.mixer.lock()
        {
            m.stop_voice(vid);
        }
    }

    pub fn destroy_level_source(&mut self, index: usize) {
        self.stop_level_source(index);
        if let Some(rt) = self.level_sources.get_mut(index) {
            rt.destroyed = true;
        }
    }

    pub fn stop_all_level_sources(&mut self) {
        let Ok(mut m) = self.mixer.lock() else { return };
        for rt in &mut self.level_sources {
            rt.source.active = false;
            if let Some(vid) = rt.voice.take() {
                m.stop_voice(vid);
            }
        }
    }

    /// Restore non-destroyed level ambient sources to their initial active state (`RestartAmbientSounds` #148).
    pub fn restart_ambient_sources(&mut self) {
        let Ok(mut m) = self.mixer.lock() else { return };
        for rt in &mut self.level_sources {
            if rt.destroyed || !rt.in_mode {
                continue;
            }
            rt.source.active = rt.initial_active;
            if !rt.source.active
                && let Some(vid) = rt.voice.take()
            {
                m.stop_voice(vid);
            }
        }
    }

    pub fn handle_script_sound(&mut self, ev: &crate::script::host::SoundEvent) {
        use crate::script::host::SoundEvent;
        match *ev {
            SoundEvent::Play(idx) => {
                self.play_level_source(idx);
            }
            SoundEvent::Stop(idx) => self.stop_level_source(idx),
            SoundEvent::Destroy(idx) => self.destroy_level_source(idx),
            SoundEvent::StopAll => self.stop_all_level_sources(),
            SoundEvent::RestartAmbient => self.restart_ambient_sources(),
            SoundEvent::Effect { id, pos } => {
                if let Err(e) = self.play_sfx(id, pos) {
                    eprintln!("warning: sfx {id:#x}: {e:#}");
                }
            }
            SoundEvent::Jingle(id) => {
                if let Err(e) = self.play_jingle(id) {
                    eprintln!("warning: jingle {id}: {e:#}");
                }
            }
        }
    }

    pub fn level_source_active(&self, index: usize) -> Option<bool> {
        self.level_sources.get(index).map(|rt| rt.source.active)
    }

    pub fn level_source_voice(&self, index: usize) -> Option<VoiceId> {
        self.level_sources.get(index).and_then(|rt| rt.voice)
    }

    pub fn level_source_destroyed(&self, index: usize) -> Option<bool> {
        self.level_sources.get(index).map(|rt| rt.destroyed)
    }

    pub fn update(&mut self, camera_center: (f32, f32), tick: u64) {
        self.camera_center = camera_center;
        let zoom = self.camera_zoom;

        // Collect random rolls before borrowing mixer/level_sources mutably.
        let mut rolls = Vec::with_capacity(self.level_sources.len());
        for _ in 0..self.level_sources.len() {
            rolls.push(self.next_rand());
        }

        let Ok(mut m) = self.mixer.lock() else { return };
        for (rt, roll) in self.level_sources.iter_mut().zip(rolls) {
            if rt.destroyed || !rt.in_mode || !rt.source.active {
                if let Some(vid) = rt.voice.take() {
                    m.stop_voice(vid);
                }
                continue;
            }

            let Some((gain, pan)) = Self::source_gain_pan(&rt.source, camera_center, zoom) else {
                continue;
            };

            match rt.source.kind {
                SourceKind::Looping | SourceKind::Periodic { min_ticks: 0, max_ticks: 0, .. } => {
                    if gain > 0.001 {
                        rt.play_loop(&mut m, gain, pan);
                    } else if let Some(vid) = rt.voice.take() {
                        m.stop_voice(vid);
                    }
                }
                SourceKind::Periodic { min_ticks, max_ticks, .. } => {
                    if let Some(vid) = rt.voice
                        && m.is_voice_playing(vid)
                    {
                        // The countdown is held while the sound plays (`0x5a9420`) [bin].
                        m.set_voice_params(vid, gain, pan);
                    } else {
                        let ended = rt.voice.take().is_some();
                        if !ended && tick < rt.next_tick {
                            continue;
                        }
                        if !ended && gain > 0.001 && let Some(buf) = &rt.buffer {
                            rt.voice = Some(m.play_buffer(Arc::clone(buf), gain, pan, false));
                        } else {
                            // Re-arm after playback (0x5a7220 [bin]) or an inaudible trigger [eng].
                            let lo = min_ticks.max(1) as u64;
                            let hi = (max_ticks as u64).max(lo);
                            rt.next_tick = tick + lo + (roll % (hi - lo + 1));
                        }
                    }
                }
                SourceKind::Triggered | SourceKind::Unknown(_) => {
                    if let Some(vid) = rt.voice {
                        if m.is_voice_playing(vid) {
                            m.set_voice_params(vid, gain, pan);
                        } else {
                            rt.voice = None;
                            rt.source.active = false;
                        }
                    }
                }
            }
        }
    }

    pub fn is_voice_playing(&self, id: VoiceId) -> bool {
        self.mixer.lock().is_ok_and(|m| m.is_voice_playing(id))
    }

    pub fn voice_duration_secs(&self, id: VoiceId) -> Option<f64> {
        self.mixer.lock().ok().and_then(|m| m.voice_duration_secs(id))
    }

    pub fn voice_level(&self, id: VoiceId) -> Option<f32> {
        self.mixer.lock().ok().and_then(|m| m.voice_level(id))
    }

    pub fn render_frames(&self, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; frames * OUTPUT_CHANNELS as usize];
        if let Ok(mut m) = self.mixer.lock() {
            m.render(&mut out);
        }
        out
    }

    pub fn render_to_wav(
        &mut self,
        out_path: &Path,
        duration_secs: f64,
        camera_center: (f32, f32),
        start_tick: u64,
    ) -> Result<RenderStats> {
        let total_frames = (duration_secs.max(0.0) * OUTPUT_SAMPLE_RATE as f64).round() as usize;
        let mut all_samples = Vec::with_capacity(total_frames * OUTPUT_CHANNELS as usize);
        let mut frames_left = total_frames;
        let mut tick = start_tick;
        while frames_left > 0 {
            self.update(camera_center, tick);
            let chunk = frames_left.min(FRAMES_PER_TICK);
            all_samples.extend_from_slice(&self.render_frames(chunk));
            frames_left -= chunk;
            tick += 1;
        }
        write_wav_i16(out_path, OUTPUT_SAMPLE_RATE, OUTPUT_CHANNELS, &all_samples)?;
        let peak = all_samples.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        let sum_sq: f64 = all_samples.iter().map(|&s| (s as f64) * (s as f64)).sum();
        let rms = if all_samples.is_empty() {
            0.0
        } else {
            (sum_sq / all_samples.len() as f64).sqrt() as f32
        };
        Ok(RenderStats { frames: total_frames, sample_rate: OUTPUT_SAMPLE_RATE, peak, rms })
    }
}

/// Default music track name for `(level_stem, mission_mode)` **[eng]**.
pub fn level_music_name(level: &str, mode: u32) -> Option<&'static str> {
    let dir = mode_dir(mode).unwrap_or("Day");
    let nf = matches!(dir, "Fog" | "Night");
    let lower = level.to_ascii_lowercase();
    if lower.starts_with("croisement") {
        Some("Cross_Amb")
    } else if lower == "sherwood" {
        Some("Sherwood")
    } else if lower == "derby" {
        Some(if nf { "Derby_NF" } else { "Derby_D" })
    } else if lower == "leicester" {
        Some(if nf { "Leicester_NF" } else { "Leicester_D" })
    } else if lower == "lincoln" {
        Some(if nf { "Lincoln_NF" } else { "Lincoln_D" })
    } else if lower == "nottingham" {
        Some(if nf { "Nottingham_NF" } else { "Nottingham_D" })
    } else if lower == "york" {
        Some(if nf { "York_NF" } else { "York_D" })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use super::*;
    use crate::formats::level::Level;
    use crate::formats::loud::parse_loud_chunk;
    use crate::formats::mission::Mission;
    use crate::gamedata::test_game_data;

    /// Reports a drop that happens while the audio thread is inside `callback`.
    struct SlowCallback {
        running: Arc<AtomicBool>,
        calls: Arc<AtomicU32>,
        dropped_while_running: Arc<AtomicBool>,
    }

    impl AudioCallback<f32> for SlowCallback {
        fn callback(&mut self, stream: &mut AudioStream, requested: i32) {
            // Own handles: without the fix `self` may be freed while this sleeps.
            let (running, calls) = (Arc::clone(&self.running), Arc::clone(&self.calls));
            running.store(true, Ordering::SeqCst);
            calls.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(2));
            let _ = stream.put_data_f32(&vec![0.0; requested.max(0) as usize]);
            running.store(false, Ordering::SeqCst);
        }
    }

    impl Drop for SlowCallback {
        fn drop(&mut self) {
            if self.running.load(Ordering::SeqCst) {
                self.dropped_while_running.store(true, Ordering::SeqCst);
            }
        }
    }

    #[test]
    fn dropping_the_stream_waits_for_the_audio_thread() {
        sdl3::hint::set("SDL_AUDIO_DRIVER", "dummy");
        sdl3::hint::set("SDL_AUDIO_DEVICE_SAMPLE_FRAMES", "128");
        let sdl = sdl3::init().unwrap();
        let audio = sdl.audio().unwrap();
        let spec = AudioSpec::new(Some(44100), Some(2), Some(AudioFormat::f32_sys()));
        let dropped_while_running = Arc::new(AtomicBool::new(false));
        for _ in 0..5 {
            let (running, calls) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU32::new(0)));
            let cb = SlowCallback {
                running: Arc::clone(&running),
                calls: Arc::clone(&calls),
                dropped_while_running: Arc::clone(&dropped_while_running),
            };
            let stream = PlaybackStream(audio.open_playback_stream(&spec, cb).unwrap());
            stream.0.resume().unwrap();
            let start = std::time::Instant::now();
            while !running.load(Ordering::SeqCst) {
                assert!(start.elapsed().as_secs() < 5, "the audio thread never ran the callback");
                std::thread::yield_now();
            }
            drop(stream);
            assert!(calls.load(Ordering::SeqCst) > 0);
        }
        assert!(!dropped_while_running.load(Ordering::SeqCst), "callback freed while the audio thread was in it");
    }

    #[test]
    fn offline_mixes_fxg_music_and_level_ambients() {
        let Some(gd) = test_game_data() else { return };
        let mut audio = Audio::new_offline(&gd).unwrap();

        let vid = audio.play_sfx(150, None).unwrap();
        assert!(vid.is_some());
        let vid_mat = audio.play_sfx_material(150, 2, Some((100.0, 100.0))).unwrap();
        assert!(vid_mat.is_some());

        audio.play_music("Sherwood").unwrap();
        audio.play_music_with_crossfade("The_Last_Dance", 0.25, true).unwrap();
        assert!(audio.play_menu_sfx(2, 1).unwrap().is_some());

        let mission = Mission::parse(&gd.read(&["DATA", "Levels", "Sherwood.rhm"]).unwrap()).unwrap();
        let level = Level::parse(&gd.read(&["DATA", "Levels", &format!("{}.rhp", mission.level)]).unwrap()).unwrap();
        let loud = parse_loud_chunk(level.raw_chunk("LOUD").unwrap()).unwrap();
        audio.set_level_sources_for_mode(&loud, mission.mode);
        audio.update((500.0, 500.0), 0);

        let frames = audio.render_frames(FRAMES_PER_TICK * 10);
        let peak = frames.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        assert!(peak > 0.01 && peak <= 1.0, "unexpected peak {peak}");
    }

    #[test]
    fn sound_sources_start_stop_destroy_and_restart_by_index() {
        use crate::script::host::SoundEvent;
        let Some(gd) = test_game_data() else { return };
        let mut audio = Audio::new_offline(&gd).unwrap();
        let mission = Mission::parse(&gd.read(&["DATA", "Levels", "H07_Not_MK.rhm"]).unwrap()).unwrap();
        let level = Level::parse(&gd.read(&["DATA", "Levels", &format!("{}.rhp", mission.level)]).unwrap()).unwrap();
        let loud = parse_loud_chunk(level.raw_chunk("LOUD").unwrap()).unwrap();
        audio.set_level_sources_for_mode(&loud, mission.mode);

        // Source 18 in Nottingham is Triggered (active=false initially).
        let pt = loud[18].area.as_ref().unwrap().closest_point((0.0, 0.0)).unwrap();
        audio.update(pt, 0);
        assert_eq!(audio.level_source_active(18), Some(false));
        assert_eq!(audio.level_source_voice(18), None);

        audio.handle_script_sound(&SoundEvent::Play(18));
        let vid = audio.level_source_voice(18).expect("triggered voice started");
        assert_eq!(audio.level_source_active(18), Some(true));
        assert!(audio.is_voice_playing(vid));

        audio.handle_script_sound(&SoundEvent::Stop(18));
        assert_eq!(audio.level_source_active(18), Some(false));
        assert_eq!(audio.level_source_voice(18), None);
        assert!(!audio.is_voice_playing(vid));

        audio.handle_script_sound(&SoundEvent::Destroy(18));
        assert_eq!(audio.level_source_destroyed(18), Some(true));
        audio.handle_script_sound(&SoundEvent::Play(18));
        assert_eq!(audio.level_source_voice(18), None);

        let sherwood_m = Mission::parse(&gd.read(&["DATA", "Levels", "Sherwood.rhm"]).unwrap()).unwrap();
        let sherwood_l = Level::parse(&gd.read(&["DATA", "Levels", &format!("{}.rhp", sherwood_m.level)]).unwrap()).unwrap();
        let sh_loud = parse_loud_chunk(sherwood_l.raw_chunk("LOUD").unwrap()).unwrap();
        audio.set_level_sources_for_mode(&sh_loud, sherwood_m.mode);
        let p3 = sh_loud[3].area.as_ref().unwrap().closest_point((0.0, 0.0)).unwrap();
        audio.update(p3, 1);
        let v3 = audio.level_source_voice(3).expect("sherwood source 3 active");
        assert!(audio.is_voice_playing(v3));

        audio.handle_script_sound(&SoundEvent::StopAll);
        assert_eq!(audio.level_source_active(3), Some(false));
        assert!(!audio.is_voice_playing(v3));

        audio.handle_script_sound(&SoundEvent::RestartAmbient);
        assert_eq!(audio.level_source_active(3), Some(true));
        audio.update(p3, 2);
        assert!(audio.level_source_voice(3).is_some());

        let voices_before = audio.active_voices();
        audio.handle_script_sound(&SoundEvent::Jingle(6));
        assert!(audio.active_voices() > voices_before, "jingle_07.wav should start a voice");
        let jingle_frames = audio.render_frames(FRAMES_PER_TICK * 5);
        assert!(jingle_frames.iter().any(|&s| s.abs() > 0.001));
    }

    /// The menu loops its own track while the mission's music waits where it was; the jingle of a won mission ends
    /// that music.
    #[test]
    fn menus_hold_the_mission_sounds() {
        let Some(gd) = test_game_data() else { return };
        let mut audio = Audio::new_offline(&gd).unwrap();
        audio.play_music("Sherwood").unwrap();
        let second = |a: &Audio| a.render_frames(OUTPUT_SAMPLE_RATE as usize).iter().any(|s| s.abs() > 0.001);
        second(&audio);
        let at = audio.current_music().unwrap().1;
        audio.set_scene(SoundScene::Menu);
        assert!(second(&audio), "Menu.wav is heard");
        assert_eq!(audio.current_music().unwrap().1, at);
        audio.set_scene(SoundScene::Movie);
        assert!(!second(&audio));
        audio.set_scene(SoundScene::Mission);
        second(&audio);
        assert!((audio.current_music().unwrap().1 - at - 1.0).abs() < 0.1);
        assert_eq!(audio.active_voices(), 1);
        audio.play_jingle(jingle::WON).unwrap();
        assert!(audio.current_music().is_none() && second(&audio));
    }

    #[test]
    fn music_tracks_position_and_resumes() {
        let Some(gd) = test_game_data() else { return };
        let mut audio = Audio::new_offline(&gd).unwrap();
        audio.play_music("Sherwood").unwrap();
        let _ = audio.render_frames(OUTPUT_SAMPLE_RATE as usize); // advance ~1.0s
        let (track, pos) = audio.current_music().expect("music playing");
        assert_eq!(track, "Sherwood");
        assert!((pos - 1.0).abs() < 0.15, "pos={pos}");

        // Resuming on a fresh audio instance seeks to ~1.0s rather than 0.0s.
        let mut audio2 = Audio::new_offline(&gd).unwrap();
        audio2.resume_music("Sherwood", Some(pos)).unwrap();
        let (track2, pos2) = audio2.current_music().expect("resumed music");
        assert_eq!(track2, "Sherwood");
        assert!((pos2 - pos).abs() < 0.05, "pos={pos} pos2={pos2}");

        // Resuming without a saved timestamp while already playing does not reset to 0.
        let _ = audio2.render_frames(OUTPUT_SAMPLE_RATE as usize / 2);
        let before = audio2.current_music().unwrap().1;
        audio2.resume_music("Sherwood", None).unwrap();
        let after = audio2.current_music().unwrap().1;
        assert!((after - before).abs() < 0.05, "restarted unexpectedly: {before} -> {after}");
    }

    #[test]
    fn dialogue_bus_barks_dialogs_and_weapon_tables_mix_offline() {
        let Some(gd) = test_game_data() else { return };
        let mut audio = Audio::new_offline(&gd).unwrap();
        assert!(audio.barks().is_some(), "Barks should load from game data");

        audio.set_sfx_volume(1.0);
        audio.set_dialogue_volume(1.0);
        audio.set_comments_volume(0.0);
        let b_vid = audio.play_bark("PCRH", 11, None).unwrap().expect("PCRH E11 playable");
        assert!(audio.is_voice_playing(b_vid));
        let silent = audio.render_frames(FRAMES_PER_TICK * 2);
        assert!(silent.iter().all(|&s| s.abs() < 1e-6), "comments_volume=0 must mute barks");

        audio.set_comments_volume(0.75);
        assert!((audio.comments_volume() - 0.75).abs() < 1e-6);
        let b_loud = audio.render_frames(FRAMES_PER_TICK * 4);
        assert!(b_loud.iter().any(|&s| s.abs() > 0.01), "comments_volume=0.75 must unmute barks");
        audio.stop_voice(b_vid);

        audio.set_dialogue_volume(0.0);
        let d_vid = audio
            .play_dialog_wav("Dialogues\\DLG_HE_D00_S00_Robin.wav")
            .unwrap()
            .expect("H05 dialogue WAV should resolve and play");
        assert!(audio.is_voice_playing(d_vid));
        let dlg_silent = audio.render_frames(FRAMES_PER_TICK * 2);
        assert!(dlg_silent.iter().all(|&s| s.abs() < 1e-6), "dialogue_volume=0 must mute dialogues");

        audio.set_dialogue_volume(0.8);
        assert!((audio.dialogue_volume() - 0.8).abs() < 1e-6);
        let spoken = audio.render_frames(FRAMES_PER_TICK * 10);
        let peak = spoken.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        assert!(peak > 0.01 && peak <= 1.0, "unexpected dialogue peak {peak}");

        // Verify all hard-coded weapon clash (0x6b8100) and armor impact (0x6b8128) WAVs load.
        let weapons = [WeaponKind::Wood, WeaponKind::Steel, WeaponKind::Club, WeaponKind::Sword];
        let armors = [ArmorKind::Leather, ArmorKind::Chainmail, ArmorKind::Plate];
        for &wa in &weapons {
            for &wb in &weapons {
                for kind in 0..=2u8 {
                    let v = audio.play_weapon_clash(kind, wa, wb, None).unwrap();
                    assert!(v.is_some(), "clash kind={kind} {wa:?}/{wb:?} failed");
                }
            }
            for &ar in &armors {
                for heavy in [false, true] {
                    let v = audio.play_armor_impact(heavy, wa, ar, None).unwrap();
                    assert!(v.is_some(), "impact heavy={heavy} {wa:?}/{ar:?} failed");
                }
            }
        }
        let mix = audio.render_frames(FRAMES_PER_TICK * 2);
        assert!(mix.iter().any(|&s| s.abs() > 0.01));
    }
}
