//! Mission music as in Game.exe (`0x413640`, `0x5a7ef0`, `0x5a7fb0`, `0x5a9420`) [bin].
//!
//! The mood is that of the worst off soldier. A worse mood starts its track at once; a better one gets a short grace period
//! so losing sight for a moment does not restart the soundtrack.

use crate::actions::NpcState;
use crate::ai::{main_state, sub};
use crate::audio::{Audio, level_music_name};
use crate::campaign::Campaign;
use crate::formats::actors::ActorKind;
use crate::scene::Scene;
use crate::script::ScriptRuntime;
use std::collections::HashMap;

const RELAX_TICKS: u64 = 6000 / crate::anim::TICK_MS;
/// A mood asked for weighs this much more, up to twice as much, and loses 1 each tick.
const ASK: u16 = 0x80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MusicMood {
    Ambient = 0,
    Alarm = 1,
    Fight = 2,
}

impl MusicMood {
    pub fn index(self) -> usize {
        self as usize
    }
}

/// Default `[ambient, alarm, fight]` tracks for a level/mode when the mission is not found in
/// `profile.cpf` or a slot is blank **[eng]**.
pub fn level_music_tracks(level: &str, mode: u32) -> [Option<String>; 3] {
    let amb = level_music_name(level, mode).map(str::to_string);
    let lower = level.to_ascii_lowercase();
    if lower == "sherwood" {
        return [amb.clone(), amb.clone(), amb];
    }
    if lower.starts_with("croisement") {
        return [
            amb,
            Some("Cross_Alarm".to_string()),
            Some("Cross_Fight".to_string()),
        ];
    }
    if matches!(lower.as_str(), "derby" | "leicester" | "lincoln" | "nottingham" | "york") {
        return [
            amb,
            Some("Cast_Alarm".to_string()),
            Some("Cast_Fight".to_string()),
        ];
    }
    [amb.clone(), amb.clone(), amb]
}

pub fn resolve_mission_music(
    campaign: Option<&Campaign>,
    mission_name: &str,
    level: &str,
    mode: u32,
) -> [Option<String>; 3] {
    let fallback = level_music_tracks(level, mode);
    let Some(c) = campaign else {
        return fallback;
    };
    // Prefer the active campaign mission record if its file matches (handles duplicate stems),
    // otherwise look up by `.rhm` file stem.
    let rec = c
        .current
        .as_deref()
        .and_then(|id| c.by_id(id))
        .filter(|m| m.file.eq_ignore_ascii_case(mission_name))
        .or_else(|| c.by_file(mission_name));
    let Some(m) = rec else {
        return fallback;
    };
    let pick = |idx: usize| {
        let s = m.music[idx].trim();
        if !s.is_empty() {
            Some(s.to_string())
        } else {
            fallback[idx].clone()
        }
    };
    [pick(0), pick(1), pick(2)]
}

/// AI alert level of a soldier (`+0x18`): 0 calm, 1 alarmed, 2 attacking (`0x4351be..0x4352fd`).
fn alert(main: u8, sub: u8) -> u8 {
    match main {
        main_state::NONE | main_state::DEFAULT => 0,
        main_state::WONDERING if sub == sub::UNDER_NET => 0,
        main_state::ATTACKING => 2,
        _ => 1,
    }
}

pub struct MissionMusic {
    tracks: [Option<String>; 3],
    /// The mood of the track that plays (`+0x280`).
    playing: MusicMood,
    active_track: Option<String>,
    /// `+0x288..+0x290`.
    weights: [u16; 3],
    /// Mood of the soldiers (`0x6c07e4`, `0x6c07e6`), `None` until the first look after a load.
    now: Option<MusicMood>,
    alerts: HashMap<usize, u8>,
    /// Pick a track at the next look (`+0x27a`).
    choose: bool,
    quieter_since: Option<u64>,
    tick: u64,
}

impl MissionMusic {
    /// A mission that starts, with its calm track.
    pub fn new(tracks: [Option<String>; 3]) -> Self {
        let active_track = tracks[0].clone();
        Self {
            tracks,
            playing: MusicMood::Ambient,
            active_track,
            weights: [0; 3],
            now: Some(MusicMood::Ambient),
            alerts: HashMap::new(),
            choose: false,
            quieter_since: None,
            tick: 0,
        }
    }

    /// A saved mission goes on with the track it was saved with.
    pub fn from_restored(tracks: [Option<String>; 3], saved_track: Option<&str>, weights: [u16; 3], tick: u64) -> Self {
        let same = |t: &Option<String>| t.as_deref().zip(saved_track).is_some_and(|(t, s)| t.eq_ignore_ascii_case(s));
        let playing = match tracks.iter().position(same) {
            Some(1) => MusicMood::Alarm,
            Some(2) => MusicMood::Fight,
            _ => MusicMood::Ambient,
        };
        let mut music = Self { playing, weights, now: None, tick, ..Self::new(tracks) };
        if let Some(t) = saved_track {
            music.active_track = Some(t.to_string());
        }
        music
    }

    pub fn initial_track(&self) -> Option<&str> {
        self.tracks[0].as_deref()
    }

    pub fn current_mood(&self) -> MusicMood {
        self.playing
    }

    pub fn active_track(&self) -> Option<&str> {
        self.active_track.as_deref()
    }

    pub fn weights(&self) -> [u16; 3] {
        self.weights
    }

    /// In the forest calm counts as alarm (`+0x213`): its calm track is only heard once, at the start.
    fn slot(mood: MusicMood, forest: bool) -> usize {
        if forest { mood.max(MusicMood::Alarm).index() } else { mood.index() }
    }

    /// `0x5a7ef0`.
    fn ask(&mut self, mood: MusicMood, forest: bool) {
        let k = Self::slot(mood, forest);
        self.weights[k] = (self.weights[k] + ASK).min(2 * ASK);
        self.choose |= k > self.playing.index();
    }

    /// The soldiers' mood is `mood`; `fell`: one of the alarmed was knocked out since the last look (`0x4136df`).
    fn observe(&mut self, mood: MusicMood, fell: bool, forest: bool) {
        let before = self.now.replace(mood);
        let slot = Self::slot(mood, forest);
        if slot < self.playing.index() {
            let since = *self.quieter_since.get_or_insert(self.tick);
            if (mood == MusicMood::Ambient && fell) || self.tick.saturating_sub(since) >= RELAX_TICKS {
                self.weights = [0; 3];
                self.weights[slot] = ASK;
                self.choose = true;
                self.quieter_since = None;
                return;
            }
        } else {
            self.quieter_since = None;
        }
        if before.is_some_and(|b| b != mood) {
            if slot > self.playing.index() {
                self.weights = [0; 3];
            }
            self.ask(mood, forest);
        }
    }

    /// The track played out (`0x5a7750`).
    fn ended(&mut self, forest: bool) {
        self.ask(self.now.unwrap_or(MusicMood::Ambient), forest);
        self.choose = true;
    }

    /// The track to start now, if any (`0x5a953f`).
    fn next_track(&mut self) -> Option<String> {
        if !std::mem::take(&mut self.choose) {
            return None;
        }
        let [calm, alarm, fight] = self.weights;
        self.playing = if fight > calm.max(alarm) {
            MusicMood::Fight
        } else if alarm > calm {
            MusicMood::Alarm
        } else {
            MusicMood::Ambient
        };
        self.active_track = self.tracks[self.playing.index()].clone().or_else(|| self.tracks[0].clone());
        self.active_track.clone()
    }

    pub fn update(&mut self, scene: &Scene, script: Option<&ScriptRuntime>, tick: u64, audio: &mut Audio) {
        let gone = tick.saturating_sub(self.tick).min(0x100) as u16;
        self.tick = tick;
        self.weights = self.weights.map(|w| w.saturating_sub(gone));
        let mut fell = false;
        let mut worst = 0;
        for npc in scene.ai.npcs.iter().filter(|n| scene.actors[n.actor].kind == ActorKind::Soldier) {
            let down = scene.actions.npcs.get(&npc.sprite).is_some_and(|a| a.state != NpcState::Active || a.tied);
            // `SetAlertState` (#123) on a man the script holds.
            let scripted = script
                .filter(|_| npc.script_locked() && !npc.attentive)
                .and_then(|rt| rt.host.world.entities.get(rt.host.world.entity_of_sprite(npc.sprite)?))
                .map(|e| e.alert.clamp(0, 2) as u8);
            let level = if down { 0 } else { scripted.unwrap_or_else(|| alert(npc.main, npc.sub)) };
            fell |= down && self.alerts.insert(npc.sprite, level).is_some_and(|before| before > 0);
            self.alerts.insert(npc.sprite, level);
            worst = worst.max(level);
        }
        let mood = [MusicMood::Ambient, MusicMood::Alarm, MusicMood::Fight][usize::from(worst)];
        let forest = scene.ai.forest;
        self.observe(mood, fell, forest);
        let fade = if self.choose && mood < self.playing { 1.0 } else { 0.0 };
        if audio.music_ended() {
            self.ended(forest);
        }
        if let Some(track) = self.next_track()
            && let Err(e) = audio.play_music_with_crossfade(&track, fade, false)
        {
            eprintln!("warning: mission music {track:?}: {e:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamedata::test_game_data;

    fn sample_tracks() -> [Option<String>; 3] {
        [
            Some("Lincoln_D".into()),
            Some("Cast_Alarm".into()),
            Some("Cast_Fight".into()),
        ]
    }

    #[test]
    fn renewed_fighting_resets_the_cooldown_even_after_loading() {
        use MusicMood::*;
        let mut m = MissionMusic::from_restored(sample_tracks(), Some("Cast_Fight"), [0, 0, 255], 10);
        m.observe(Ambient, false, false);
        m.tick += RELAX_TICKS - 1;
        m.observe(Fight, false, false);
        assert_eq!(m.next_track(), None);
        m.tick += 1;
        m.observe(Alarm, false, false);
        assert_eq!(m.next_track(), None);
        m.tick += RELAX_TICKS;
        m.observe(Ambient, false, false);
        assert_eq!(m.next_track().as_deref(), Some("Lincoln_D"));
    }

    /// A track can end during the grace period. The last knockout still switches immediately.
    #[test]
    fn escalation_track_end_and_last_knockout() {
        use MusicMood::*;
        let mut m = MissionMusic::new(sample_tracks());
        m.observe(Alarm, false, false);
        assert_eq!(m.next_track().as_deref(), Some("Cast_Alarm"));
        m.weights[1] -= 1; // a tick later
        m.observe(Fight, false, false);
        assert_eq!(m.next_track().as_deref(), Some("Cast_Fight"));
        m.weights = [0, 0, 28];
        m.observe(Ambient, false, false);
        assert_eq!(m.next_track(), None);
        m.weights = [0; 3];
        m.ended(false);
        assert_eq!(m.next_track().as_deref(), Some("Lincoln_D"));
        m.observe(Fight, false, false);
        m.next_track();
        m.observe(Ambient, true, false);
        assert_eq!(m.next_track().as_deref(), Some("Lincoln_D"));

        // The forest has no calm: after its first track comes the alarm track.
        let mut m = MissionMusic::new(sample_tracks());
        m.ended(true);
        assert_eq!(m.next_track().as_deref(), Some("Cast_Alarm"));
        m.ended(true);
        assert_eq!(m.next_track().as_deref(), Some("Cast_Alarm"));
    }

    #[test]
    fn campaign_mission_music_tracks_resolve_and_follow_the_soldiers() {
        let Some(gd) = test_game_data() else { return };
        let c = Campaign::load(&gd, 1).unwrap();
        let mut audio = Audio::new_offline(&gd).unwrap();

        for m in c.missions.iter().filter(|m| m.playable()) {
            for (slot, name) in m.music.iter().enumerate() {
                assert!(
                    !name.trim().is_empty(),
                    "mission {} ({}) has empty music[{slot}]",
                    m.id,
                    m.file
                );
                assert!(
                    audio.resolve_music_path(name).is_ok(),
                    "mission {} ({}) music[{slot}] = {:?} missing on disk",
                    m.id,
                    m.file,
                    name
                );
            }
        }

        let tracks = resolve_mission_music(Some(&c), "H01_Lin_VL", "lincoln", 1);
        assert_eq!(tracks[0].as_deref(), Some("Lincoln_D"));
        assert_eq!(tracks[1].as_deref(), Some("Cast_Alarm"));
        assert_eq!(tracks[2].as_deref(), Some("Cast_Fight"));

        let mut mm = MissionMusic::new(tracks);
        audio.play_music(mm.initial_track().unwrap()).unwrap();
        assert_eq!(audio.current_music().map(|(n, _)| n), Some("Lincoln_D"));

        let mut scene = Scene::load(&gd, "H01_Lin_VL").unwrap();
        let soldier = scene.ai.npcs.iter().position(|n| scene.actors[n.actor].kind == ActorKind::Soldier).unwrap();
        for (main, track) in [(main_state::SEEKING, "Cast_Alarm"), (main_state::ATTACKING, "Cast_Fight")] {
            mm.update(&scene, None, 0, &mut audio);
            scene.ai.npcs[soldier].main = main;
            mm.update(&scene, None, 1, &mut audio);
            assert_eq!(audio.current_music().map(|(n, _)| n), Some(track));
        }

        let pcm = audio.render_frames(crate::audio::FRAMES_PER_TICK * 5);
        let peak = pcm.iter().fold(0.0f32, |acc, &x| acc.max(x.abs()));
        assert!(peak > 0.001 && peak <= 1.0, "peak={peak}");
    }
}
