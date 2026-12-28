//! Campaign: the mission table (`profile.cpf` section 5) and the rules that decide which missions the campaign map
//! offers (`RHCampaign.cpp`); turn and selection rules in `notes/game-flow.md` and `notes/campaign.md`.
//! Record (serializer `FUN_00566570`, offsets in the 0xf4-byte object; strings are `u16 length + bytes`): `u32
//! id`, `str location` (+4), `str file` (+0x14), `str name` (+0x24), `u32 type` (+0x34), `u32 location id`
//! (+0x3c), `u8` (+0x38), `u16 lifetime` (+0x4c), `u8 obligatory` (+0x5f), `u16` (+0x52), `u32 min, max`
//! (+0x40/+0x44), `u32 n + n × u32 required` (+0x98), `n + ids excluded` (+0xa8), `u16` ×3 (+0x48/+0x4a band
//! window, +0x4e chance %), `u16 priority` (+0x50), `n + u32 PC index` (+0x78), `u8` (+0x54, level gated), `u8 ×
//! 9` (+0x55), `u8 × 3` (+0x60), `u16 × 7` (+0x64; +0x68..+0x70 = [`Strategy`]), `str × 3` music
//! (+0xc4/+0xd4/+0xe4).

use crate::formats::reader::{Reader, latin1};
use anyhow::{Context, Result, bail};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Mission kinds (field +0x34, `FUN_00566570` `0x56685d`, checked at `0x4c722a` & `0x50e0f0`) **[bin]**.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissionType {
    Story,
    Attack,
    Ambush,
    Headquarters,
    Defence,
    Tactical,
    Other(u32),
}

impl MissionType {
    fn from_u32(v: u32) -> MissionType {
        match v {
            0 => MissionType::Story,
            1 => MissionType::Attack,
            3 => MissionType::Ambush,
            4 => MissionType::Headquarters,
            5 => MissionType::Defence,
            6 => MissionType::Tactical,
            v => MissionType::Other(v),
        }
    }
    /// The strategic kinds (1 and 5) use their own appearance filter and expire with consequences.
    pub fn strategic(self) -> bool {
        matches!(self, MissionType::Attack | MissionType::Defence)
    }
}

#[derive(Debug, Clone)]
pub struct CampaignMission {
    /// Two-letter id (`HA`, `SA`, `EZ` …).
    pub id: String,
    pub location: String,
    /// `.rhm` stem, or `Impossible_mission` for missions without a level.
    pub file: String,
    pub name: String,
    pub kind: MissionType,
    pub location_id: u32,
    /// Campaign turns the mission stays on offer (+0x4c).
    pub lifetime: u16,
    pub obligatory: bool,
    /// Production effort (+0x52): 0 HQ/defence, 200 tactical, 300–800 ambush, 600–800 story/attack [bin].
    pub effort: u16,
    /// Money window (+0x40, +0x44) on campaign value 1; max 200000 = none (`0x54c800`) [c].
    pub window: (u32, u32),
    pub requires: Vec<String>,
    pub excludes: Vec<String>,
    /// Appearance chance in percent (+0x4e).
    pub chance: u16,
    /// Lower = preferred among missions at the same location (+0x50).
    pub priority: u16,
    /// Required player characters (indices into the PC table; +0x78, confirmed).
    pub pcs: Vec<u32>,
    /// Skills (+0x88, #170): one per SCOT start flag in the level (`0x56b8d0`, [`scot_skills`]) [c].
    pub required_skills: Vec<u32>,
    /// Number of SCOT deployment starts in the mission level (+0x72; default 5 on invalid data).
    pub deployment_count: u16,
    /// The start points themselves (empty before the level is read).
    pub starts: Vec<StartPoint>,
    /// Ambient, alarm and fight music (`DATA/Musics/<name>.wav`).
    pub music: [String; 3],
    /// +0x38: false = loaded directly when it is the only offer, true = through the HQ and map (`0x4539f0`).
    pub via_hq: bool,
    /// +0x60..+0x62: strategic level set on victory / defeat / expiry, 0xff = unchanged (`0x456e40`; `0x45655c`,
    /// `0x456574`, `0x456128`).
    pub level_change: [u8; 3],
    /// +0x64/+0x66: recruits after a victory, `lo + (hi − lo) × survivors share` (`0x4e3260`) [c].
    pub recruits: (u16, u16),
    /// Band size window +0x48/+0x4a (`FUN_0054c800`: `min <= band <= max`; 0..10000 in the table).
    pub band_window: (u16, u16),
    /// +0x54 = 1: the nine flags at +0x55 indexed by the strategic level (`0x54c800`).
    pub level_gate: Option<[u8; 9]>,
    /// Coat-of-arms ("blazon") fields of the strategic missions (+0x68..+0x70).
    pub strategy: Strategy,
}

/// Coat-of-arms fields of an attack / defence mission (`0x514730`, `0x525040`, `0x455a70`) [c].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Strategy {
    /// +0x68: coats of arms (campaign value 3) that win the mission.
    pub goal: u16,
    /// +0x6a: coats only the mission itself can win (`0x456190`, `0x456230`, `0x4561d0`).
    pub reserve: u16,
    /// +0x6c: price of the first coat of arms bought (offer entry +6, `0x54c6de`) [bin].
    pub price: u16,
    /// +0x6e: the price rises by this much with each coat bought (`FUN_00525040`).
    pub price_step: u16,
    /// +0x70: merry men per coat of arms ("peasant to blazon quotation", `FUN_00455a70`).
    pub men_per_coat: u16,
}

impl Strategy {
    /// Coats of arms the player can add on the map (`+0x68 − +0x6a`).
    pub fn fillable(&self) -> i32 {
        i32::from(self.goal) - i32::from(self.reserve)
    }
}

impl CampaignMission {
    pub fn playable(&self) -> bool {
        !self.file.eq_ignore_ascii_case("Impossible_mission") && self.kind != MissionType::Headquarters
    }
}

fn tag(v: u32) -> String {
    latin1(&v.to_le_bytes()).trim_end_matches('\0').to_string()
}

fn parse_record(r: &mut Reader) -> Result<CampaignMission> {
    let id = tag(r.u32()?);
    let location = r.str16()?;
    let file = r.str16()?;
    let name = r.str16()?;
    let kind = MissionType::from_u32(r.u32()?);
    let location_id = r.u32()?;
    let via_hq = r.u8()? != 0;
    let lifetime = r.u16()?;
    let obligatory = r.u8()? != 0;
    let effort = r.u16()?;
    let window = (r.u32()?, r.u32()?);
    let list = |r: &mut Reader| -> Result<Vec<u32>> {
        let n = r.u32()? as usize;
        if n > 64 {
            bail!("list of {n} entries");
        }
        (0..n).map(|_| r.u32()).collect()
    };
    let requires = list(r)?.into_iter().map(tag).collect();
    let excludes = list(r)?.into_iter().map(tag).collect();
    let band_window = (r.u16()?, r.u16()?);
    let chance = r.u16()?;
    let priority = r.u16()?;
    let pcs = list(r)?;
    let gated = r.u8()? == 1; // +0x54
    let mut flags = [0u8; 9];
    flags.copy_from_slice(r.bytes(9)?);
    let level_gate = gated.then_some(flags);
    let level_change = [r.u8()?, r.u8()?, r.u8()?];
    let extras: Vec<u16> = (0..7).map(|_| r.u16()).collect::<Result<_>>()?;
    let recruits = (extras[0], extras[1]);
    let strategy = Strategy { goal: extras[2], reserve: extras[3], price: extras[4], price_step: extras[5], men_per_coat: extras[6] };
    let music = [r.str16()?, r.str16()?, r.str16()?];
    Ok(CampaignMission {
        id,
        location,
        file,
        name,
        kind,
        location_id,
        lifetime,
        obligatory,
        effort,
        window,
        requires,
        excludes,
        chance,
        priority,
        pcs,
        // +0x88 is not in the table: the SCOT loader `FUN_0056b8d0` fills it ([`scot_skills`]).
        required_skills: Vec::new(),
        deployment_count: 5,
        starts: Vec::new(),
        music,
        via_hq,
        level_change,
        recruits,
        band_window,
        level_gate,
        strategy,
    })
}

pub fn parse_missions(d: &[u8]) -> Result<Vec<CampaignMission>> {
    let mut from = 0;
    while let Some(off) = d[from..].windows(4).position(|w| w == b"HQ\0\0").map(|p| p + from) {
        from = off + 1;
        if off < 4 {
            continue;
        }
        let n = u32::from_le_bytes(d[off - 4..off].try_into().unwrap()) as usize;
        if !(1..1000).contains(&n) {
            continue;
        }
        let mut r = Reader::range(d, off, d.len());
        let parsed: Result<Vec<_>> = (0..n).map(|_| parse_record(&mut r)).collect();
        if let Ok(v) = parsed
            && v.iter().all(|m| !m.id.is_empty() && m.id.chars().all(|c| c.is_ascii_uppercase()))
        {
            return Ok(v);
        }
    }
    bail!("mission table not found in profile.cpf")
}

/// Skill ids of the ten SCOT start flags, in file order (`0x56b8d0`) [c].
pub const SCOT_FLAG_SKILLS: [u32; 10] = [0x15, 0x16, 0x1c, 1, 0x19, 0x1b, 2, 9, 0xd, 0x17];

/// A SCOT start point as the team is placed on it (`0x453e60`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartPoint {
    /// Names a fixed hero (`+0x18`), 0 = none.
    pub fixed: u8,
    /// Skills its hero must have ([`SCOT_FLAG_SKILLS`]).
    pub skills: Vec<u32>,
}

/// The SCOT start points of a level.
pub fn scot_starts(rhm: &[u8]) -> Result<Vec<StartPoint>> {
    use crate::formats::chunk;
    let (_, chunks) = chunk::read_container(rhm, b"DUTY")?;
    for c in chunks.iter().filter(|c| &c.tag == b"BOYZ") {
        for sub in chunk::subchunks(rhm, c.start, c.end)? {
            if &sub.tag != b"SCOT" {
                continue;
            }
            let mut r = Reader::range(rhm, sub.start, sub.end);
            return r.list(|r| {
                // x, y, dir, action, sight_area, area, layer, light (0x16 bytes, `FUN_005f5370(0x16)`)
                r.skip(0x16)?;
                let mut f = [0u8; 10];
                f.copy_from_slice(r.bytes(10)?);
                if r.u8()? != 0 {
                    r.str16()?;
                }
                let skills = SCOT_FLAG_SKILLS.iter().zip(f).filter(|&(_, on)| on != 0).map(|(&s, _)| s).collect();
                Ok(StartPoint { fixed: r.u8()?, skills })
            });
        }
    }
    Ok(Vec::new())
}

/// Union of the skills of a level's start points, in first-seen order.
fn scot_skills(starts: &[StartPoint]) -> Vec<u32> {
    let mut out = Vec::new();
    for &s in starts.iter().flat_map(|p| &p.skills) {
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// Small LCG standing in for the CRT `rand()` (15-bit output).
#[derive(Debug, Clone)]
struct Rand(u32);

impl Rand {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.0 >> 16) & 0x7fff
    }
}

/// PC profiles of `profile.cpf` section 3 by index: 0–6 heroes, 7–9 merry men.
pub const PC_PROFILES: [&str; 10] =
    ["RobinHood", "RobinTown", "LittleJohn", "Friar Tuck", "Stuteley", "WillScarlet", "LadyMarian", "MerryManA", "MerryManB", "MerryManC"];

/// First merry-man profile (non-hero, the pool #241 recruits from, `FUN_004524b0`).
pub const FIRST_MERRY_MAN: u32 = 7;

/// The HQ mission (table record `HQ`, location 8).
pub const HQ_FILE: &str = "Sherwood";
pub const HQ_LOCATION: u32 = 8;

/// The epilogue level (record `EY`, never offered). WinMain `0x40b436..0x40b726`: H12 won at level 9 plays
/// `Outro.vid` and sets 10; 10 loads `SherwoodOutro` with the heroes and sets 11; above 9 the campaign ends.
pub const OUTRO_FILE: &str = "SherwoodOutro";
/// Missions remembered by the "recently played" filter (`campaign+0x188`, max 3).
pub const HISTORY_LEN: usize = 3;
/// Relics needed for the epilogue (`0x40b5c3`, `campaign+0x84`) [bin].
pub const RELICS_FOR_EPILOGUE: usize = 7;

/// Mission holding each relic `0..=6` [data]; for auto-play and the v<6 save migration [eng].
pub const RELIC_MISSIONS: [&str; 7] = ["S05_Yrk_EC", "S04_Der_EC", "H10_Yor_VL", "H09_Not_VL", "H03_Der_MK", "H04_Lei_VL", "H07_Not_MK"];

/// Strategic level set after the final victory (`Outro.vid` due, the epilogue next).
pub const LEVEL_OUTRO: u8 = 10;
/// Strategic level of a finished campaign (set when the epilogue loads; also EY's +0x60).
pub const LEVEL_OVER: u8 = 11;

/// #174's fallback without a mission (`0x579300`); a chosen mission gives its SCOT start count.
pub const MAX_TEAM: usize = 5;

/// Location ids (+0x3c) = button slots of the campaign map (`RHMenuCampaignMap`, 10 slots; 0 unused).
pub const LOCATION_NAMES: [&str; 10] =
    ["", "Forest crossroads (west)", "Forest crossroads (south)", "Forest crossroads (east)", "Derby", "Leicester", "Lincoln", "Nottingham", "Sherwood", "York"];

pub fn pc_profile(i: u32) -> Option<&'static str> {
    PC_PROFILES.get(i as usize).copied()
}

pub fn pc_index(name: &str) -> Option<u32> {
    let n = name.split(" (").next().unwrap_or(name).trim();
    PC_PROFILES.iter().position(|p| p.eq_ignore_ascii_case(n)).map(|i| i as u32)
}

pub fn pc_display_name(i: u32) -> &'static str {
    match i {
        0 | 1 => "Robin Hood",
        2 => "Little John",
        3 => "Friar Tuck",
        4 => "Stuteley",
        5 => "Will Scarlet",
        6 => "Maid Marian",
        _ => "Merry Man",
    }
}

/// Action / skill id names of the parser's table (`0x56c700`) [bin]; wording [eng], after `Level.res TEXT 0xf443b`
/// [304]–[319].
pub fn skill_name(id: u32) -> &'static str {
    match id {
        1 => "Use bow",
        2 | 3 => "Knock out an enemy",
        4 => "Throw a money purse",
        5 => "Use the catapult",
        6 | 7 => "Protect with the shield",
        8 => "Strangle an enemy",
        9 => "Use a lever",
        10 => "Give someone a leg-up",
        11 => "Throw an apple",
        12 => "Put down a goatskin of beer",
        13 | 14 => "Eat a leg of lamb",
        15 => "Spy",
        16 => "Heal a character",
        17 => "Throw a net",
        18 => "Imitate a beggar",
        19 => "Throw a wasps' nest",
        20 => "Whistle",
        21 => "Climb",
        22 => "Jump",
        23 => "Search",
        24 => "Revive a character",
        25 | 26 => "Carry a body",
        27 => "Tie up an enemy",
        28 => "Pick locks",
        29 => "Finish off an enemy",
        _ => "Special action",
    }
}

/// Camp requirement icon frame (`DEFAULT.RES PICC 0xf3`) of a skill (`0x5dcb10`) [bin].
pub fn skill_icon_frame(id: u32) -> usize {
    match id {
        1 => 1,
        2 | 3 => 7,
        9 => 5,
        13 | 14 => 9,
        21 => 3,
        22 => 4,
        23 => 10,
        25 | 26 => 2,
        27 => 8,
        28 => 6,
        _ => 0,
    }
}

/// Camp required-character portrait frame (`PICC 0xf2`) by profile (`0x5dcbb0`) [bin].
pub fn required_portrait_frame(profile: u32) -> usize {
    match profile {
        0 | 1 => 1,
        2 => 4,
        3 => 5,
        4 => 2,
        5 => 3,
        6 => 6,
        _ => 0,
    }
}

/// Robin in the forest or in town is the same member (profiles 0 and 1 share "Robin des bois").
pub(crate) fn same_pc(a: u32, b: u32) -> bool {
    a == b || (a <= 1 && b <= 1)
}

/// State of a band member between missions **[eng: Game.exe has only his health]**.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberState {
    Ready,
    /// Came back knocked out, dead or tied: rests in Sherwood (healed on the next HQ visit).
    Wounded,
}

/// A band member (`campaign+0x118`): profile +0x40, health +0x14 (≤ 100), experience `[combat, archery]` with
/// progress and level (`0x51d4e0`, #241/#242), slot ammunition (+0x600) [bin].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// PC profile index ([`PC_PROFILES`]).
    pub profile: u32,
    pub health: u8,
    pub state: MemberState,
    /// `[combat, archery]` experience levels (`0..=100`).
    pub exp: [i32; 2],
    /// `[combat, archery]` sub-level experience progress (`0..100`, `0x51d4e0`) **[bin]**.
    pub exp_progress: [u8; 2],
    /// Carried slot charges across missions (`None` = use difficulty-adjusted profile defaults).
    pub ammo: Option<[u16; 3]>,
    /// His start point in Sherwood (`+0x3c`), none while he is away.
    pub camp_spot: Option<u16>,
    /// A merry man's own name (`+0x2c`).
    pub name: Option<ManName>,
}

/// First and last name of a merry man: entries of the two lists of 22 in `TEXT 0xf443b` (from 100 and 122) [bin].
pub type ManName = [u8; 2];
const NAMES_PER_LIST: u32 = 22;

/// Draw a name, again up to 10 times while somebody in `taken` has it (`0x55c055`) [bin].
pub fn random_name(seed: u32, taken: &[ManName]) -> ManName {
    let mut rng = Rand(seed);
    let mut draw = || [0; 2].map(|_| (rng.next() % NAMES_PER_LIST) as u8);
    let mut name = draw();
    for _ in 1..10 {
        if !taken.contains(&name) {
            break;
        }
        name = draw();
    }
    name
}

impl Member {
    pub fn new(profile: u32) -> Member {
        Member { profile, health: 100, state: MemberState::Ready, exp: [0, 0], exp_progress: [0, 0], ammo: None, camp_spot: None, name: None }
    }
    pub fn rhs(&self) -> &'static str {
        pc_profile(self.profile).unwrap_or("MerryManA")
    }
    /// The member as the deployed PC's experience object (`+0x1c4` = the member, `0x55bc90`) **[bin]**.
    pub fn experience(&self) -> crate::actions::stats::Experience {
        crate::actions::stats::Experience {
            level: self.exp,
            progress: self.exp_progress.map(u32::from),
        }
    }
    pub fn set_experience(&mut self, e: crate::actions::stats::Experience) {
        self.exp = e.level.map(|l| l.clamp(0, 100));
        self.exp_progress = e.progress.map(|p| p.min(99) as u8);
    }
    pub fn is_hero(&self) -> bool {
        self.profile < FIRST_MERRY_MAN
    }
    /// `0x51d4e0` [bin]: every 100 points raise `exp[skill]` (0 combat, 1 archery) by 1 up to 100. Returns levels
    /// gained.
    pub fn add_experience(&mut self, skill: usize, points: u32) -> i32 {
        if skill >= 2 || points == 0 {
            return 0;
        }
        let before = self.exp[skill];
        let mut prog = u32::from(self.exp_progress[skill]).saturating_add(points);
        let level = self.exp[skill].clamp(0, 100) as u32;
        if level < 100 && prog >= 100 {
            let new_level = (level + prog / 100).min(100);
            self.exp[skill] = new_level as i32;
            prog %= 100;
        }
        self.exp_progress[skill] = (prog % 100) as u8;
        self.exp[skill] - before
    }
    /// Heal up to 100 (`0x484360`) [bin]; full health makes him [`MemberState::Ready`]. Returns the gain.
    pub fn heal(&mut self, amount: i32) -> u8 {
        if amount <= 0 {
            return 0;
        }
        let before = self.health;
        let next = (i32::from(self.health) + amount).clamp(0, 100) as u8;
        self.health = next;
        if next >= 100 {
            self.state = MemberState::Ready;
        }
        next.saturating_sub(before)
    }
}

/// `GetMaxItemAmmo` (`0x49d5e0`) [bin]: Easy 12 → 15 and 6 → 8, Hard 12 → 9 and 6 → 4.
pub fn max_slot_ammo(base: u16, difficulty: u8) -> u16 {
    match difficulty {
        0 => match base {
            12 => 15,
            6 => 8,
            other => other,
        },
        2 => match base {
            12 => 9,
            6 => 4,
            other => other,
        },
        _ => base,
    }
}

/// Sherwood production sectors (`campaign+0x78`, `0x45689a`) [bin].
pub const PRODUCTION_SECTOR_COUNT: usize = 13;
const AUTO_STOCK_LIMIT: u16 = 50;

/// The 13 production sector kinds (`0x580350`, `0x5806c0`, `0x580d20`, `sherwood.scb`) [bin + data].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProductionKind {
    Arrows, Purses, Stones, Apples, Ale, Meat, Herbs, Nets, Wasps,
    Archery, Combat, Healing, Trophies,
}

impl ProductionKind {
    pub const ALL: [Self; PRODUCTION_SECTOR_COUNT] = [
        Self::Arrows, Self::Purses, Self::Stones, Self::Apples, Self::Ale, Self::Meat, Self::Herbs,
        Self::Nets, Self::Wasps, Self::Archery, Self::Combat, Self::Healing, Self::Trophies,
    ];

    pub fn from_index(i: usize) -> Option<Self> {
        Self::ALL.get(i).copied()
    }

    pub const fn index(self) -> usize {
        self as usize
    }

    /// Item (FUN_00580350), leader profile (0x5806c0) [bin], rate and spawn points
    /// (sherwood.scb #199/#200 [data], 5 items per point at 0x580bf0).
    const fn defaults(self) -> (Option<u32>, Option<u32>, u16, u16) {
        use ProductionKind::*;
        match self {
            Arrows => (Some(1), Some(0), 5, 10),
            Purses => (Some(4), Some(0), 5, 5),
            Stones => (Some(5), Some(5), 5, 5),
            Apples => (Some(11), Some(4), 5, 5),
            Ale => (Some(12), Some(3), 5, 5),
            Meat => (Some(13), Some(3), 5, 5),
            Herbs => (Some(16), Some(6), 5, 7),
            Nets => (Some(17), Some(4), 5, 3),
            Wasps => (Some(19), Some(3), 5, 3),
            Archery => (None, Some(0), 170, 0),
            Combat => (None, Some(2), 340, 0),
            Healing => (None, Some(3), 20, 0),
            Trophies => (None, None, 5, 7),
        }
    }

    pub const fn item_id(self) -> Option<u32> {
        self.defaults().0
    }

    /// Sector producing `item_id` (inverse of [`Self::item_id`]).
    pub fn from_item_id(item_id: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.item_id() == Some(item_id))
    }

    pub const fn leader_profile(self) -> Option<u32> {
        self.defaults().1
    }

    pub const fn is_item(self) -> bool {
        self.item_id().is_some()
    }

    pub const fn is_training(self) -> bool {
        matches!(self, ProductionKind::Archery | ProductionKind::Combat)
    }

}

/// `RHSectorProduction` (`0x580050` / `0x580970`) [bin].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionSector {
    pub kind: ProductionKind,
    /// Production rate set by `#199 SetProductionZone` (`+0x04`).
    pub rate: u16,
    /// Number of `#200 AddProductionZonePoint` spawn points; reserve cap is `spawn_points * 5` (`0x580cf4`).
    pub spawn_points: u16,
    /// Band indices currently assigned to this sector (`+0x1c`).
    pub workers: Vec<usize>,
    /// Current reserve stock for item sectors `0..=8` (`+0x2c`).
    pub stock: u16,
    /// Output of the last turn (`+0x2e`): items, XP (sectors 9, 10) or HP (11).
    pub last_produced: u16,
    /// Reserve reached `capacity()` on the last production tick (`+0x30`, `0x580cfd`).
    pub reserve_full: bool,
}

impl ProductionSector {
    pub fn new(kind: ProductionKind) -> Self {
        let (_, _, rate, spawn_points) = kind.defaults();
        Self {
            kind,
            rate,
            spawn_points,
            workers: Vec::new(),
            stock: 0,
            last_produced: 0,
            reserve_full: false,
        }
    }

    /// Reserve item capacity (`points.len() * 5`, `0x580cf4`) **[bin]**.
    pub fn capacity(&self) -> u16 {
        self.spawn_points.saturating_mul(5)
    }

    /// Whether the sector's leader hero is currently assigned to this sector (`FUN_005806c0`) **[bin]**.
    pub fn leader_in_sector(&self, band: &[Member]) -> Option<u32> {
        let want = self.kind.leader_profile()?;
        self.workers
            .iter()
            .filter_map(|&b| band.get(b))
            .find(|m| same_pc(m.profile, want))
            .map(|m| m.profile)
    }
}

/// One item line in [`ProductionReport`] (`0x5a1550`) **[bin]**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionItemEntry {
    pub kind: ProductionKind,
    pub produced: u16,
    pub stock: u16,
    pub workers: usize,
    pub leader: Option<u32>,
    pub reserve_full: bool,
}

/// One training or healing line in [`ProductionReport`] (`0x5a1f80`) **[bin]**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionActivityEntry {
    pub kind: ProductionKind,
    /// Workers excluding the leader hero (`0x5a1fd6..0x5a1fda`) **[bin]**.
    pub men: usize,
    pub leader: Option<u32>,
    /// XP points gained (`Archery`/`Combat`) or HP healed (`Healing`) per worker on the last turn.
    pub amount: u32,
}

/// Snapshot of the Sherwood production report (`0x5a1c30` + `0x5a1900`) **[bin]**.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProductionReport {
    pub items: Vec<ProductionItemEntry>,
    pub activities: Vec<ProductionActivityEntry>,
    /// Running campaign total score (`TEXT[79]`).
    pub total_score: i32,
    /// Running campaign spared-lives percentage (`TEXT[81]`).
    pub spared_pct: u32,
    /// Running campaign total mission duration in seconds (`TEXT[83]`, formatted `HH:MM`).
    pub total_duration_secs: u32,
    /// Jobs given out on the last departure, by workplace [eng].
    pub auto_jobs: Vec<(ProductionKind, Vec<u32>)>,
}

impl ProductionReport {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.activities.is_empty()
    }
}

/// Where the campaign goes after a mission (`FUN_004539f0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destination {
    Mission(usize),
    Hq,
    Finished,
}

/// An offered mission as the campaign map shows it (`FUN_00527c00`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapMark {
    pub mission: usize,
    /// Map slot = location id 1..9.
    pub location: u32,
    pub age: u16,
    /// Last turn on offer (`age == lifetime − 1`, slot +0x9a: the marker blinks).
    pub last_turn: bool,
}

/// Campaign state for the script host: built by [`Campaign::hq_link`], read back by [`Campaign::absorb`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HqLink {
    /// The loaded mission is the HQ (location 8): #174 is allowed (0x579300).
    pub in_hq: bool,
    /// #172: two-letter id (`u32` LE) of the mission chosen on the map (`campaign+0x17c`), 0 = none.
    pub chosen: i32,
    /// #171: id of the mission played before the current one (`campaign+0x174`).
    pub previous: i32,
    /// #174: chosen mission's SCOT start count (written to `campaign+0x72`) or 5 with none chosen.
    pub hq_method: i32,
    /// Next mission team (`campaign+0x1b4`) as band indices (#163–#166, `0x579210`, `0x455400`) [bin].
    pub team: Vec<usize>,
    /// Profile index of each band member (`0..band.len()`), for #170 and HQ PC↔member pairing.
    pub band_profiles: Vec<u32>,
    /// Their start points in Sherwood ([`Member::camp_spot`]).
    pub band_spots: Vec<Option<u16>>,
    /// Required PCs of the chosen mission (+0x78): #167/#168/#169/#170.
    pub required: Vec<u32>,
    /// Mission skills from +0x88 for #170.
    pub required_skills: Vec<u32>,
    /// PC profile action slots (+0x48, three) and skill ids (+0x5c, four), keyed by profile index.
    pub profile_skills: HashMap<u32, Vec<u32>>,
    /// PCs added to the band by #232 `AddPCToGang` (profile indices).
    pub gang_added: Vec<u32>,
    /// #241 requests `(profile index 1-based, combat, archery)`.
    pub recruits: Vec<(i32, i32, i32)>,
    /// #242 requests `(profile, combat, archery)`.
    pub experiences: Vec<(u32, i32, i32)>,
    /// HQ: reserve stock of sectors `0..=8` (`+0x2c`) for the piles (`0x580b70`).
    pub reserve: Vec<u16>,
    /// HQ: piles left on the ground (`0x580430`); [`Campaign::absorb`] makes it the stock.
    pub reserve_left: Option<Vec<u16>>,
    /// HQ: the collected relics (`campaign+0x84`) to lay out on sector 12's points (`0x580e80`).
    pub relics: Vec<u16>,
}

impl HqLink {
    /// #170's checks; Robin's forest and town profiles are the same.
    pub fn team_valid(&self) -> bool {
        let profile = |b: usize| self.band_profiles.get(b).copied();
        self.required
            .iter()
            .all(|&required| self.team.iter().filter_map(|&b| profile(b)).any(|p| same_pc(p, required)))
            && self.required_skills.iter().all(|&skill| {
                self.team
                    .iter()
                    .filter_map(|&b| profile(b))
                    .any(|p| self.profile_skills.get(&p).is_some_and(|skills| has_skill(skills, skill)))
            })
    }
}

/// `0x4574b0` [c]: action slots (+0x48) or skills (+0x5c); 3 also counts for 2, 14 for 13, 26 for 25.
pub fn has_skill(skills: &[u32], s: u32) -> bool {
    skills.iter().any(|&k| k == s || (s == 2 && k == 3) || (s == 13 && k == 14) || (s == 25 && k == 26))
}

/// Two-letter mission id as Game.exe stores it (`u32` little endian).
pub fn id_value(id: &str) -> i32 {
    let mut b = [0u8; 4];
    for (d, s) in b.iter_mut().zip(id.bytes()) {
        *d = s;
    }
    i32::from_le_bytes(b)
}

/// Fill the SCOT starts: a non-zero `last` fixes that hero (`0x453e60`), free points take the rest in the order of
/// [`Campaign::placed_team`], where an empty name leaves a point empty.
pub fn assign_team(lasts: &[u8], team: &[String]) -> Vec<Option<String>> {
    let mut left: Vec<&String> = team.iter().collect();
    let mut out: Vec<Option<String>> = lasts
        .iter()
        .map(|&l| {
            let fixed = crate::anim::scot_fixed_hero(l)?;
            let pos = left.iter().position(|m| pc_index(m).zip(pc_index(fixed)).is_some_and(|(a, b)| same_pc(a, b)));
            Some(match pos {
                Some(p) => left.remove(p).clone(),
                None => fixed.to_string(),
            })
        })
        .collect();
    for (slot, &l) in out.iter_mut().zip(lasts) {
        if l == 0 || crate::anim::scot_fixed_hero(l).is_none() {
            *slot = (!left.is_empty()).then(|| left.remove(0).clone()).filter(|n| !n.is_empty());
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct Campaign {
    pub missions: Vec<CampaignMission>,
    pub done: HashSet<String>,
    /// Campaign turns each mission has been on offer.
    pub age: HashMap<String, u16>,
    /// Missions offered on the campaign map this turn (indices into `missions`).
    pub offer: Vec<usize>,
    /// Missions that dropped out unplayed (expired).
    pub expired: HashSet<String>,
    pub failed: HashMap<String, u32>,
    /// Renown / completed mission count (incremented on campaign victories).
    pub renown: u32,
    rng: Rand,
    /// Apply the random appearance filter (off = every eligible mission appears; tests, `--campaign`).
    pub random_appearance: bool,
    /// Mission chosen on the campaign map (`+0x17c`), played next.
    pub chosen: Option<String>,
    /// Mission being played (`+0x178`, `HQ` in Sherwood) and the one before (`+0x174`).
    pub current: Option<String>,
    pub previous: Option<String>,
    /// Strategic level (`+0x100`, 0xff = none): Richard's banners on the map (`FUN_00527ae0`).
    pub level: Option<u8>,
    /// Robin's band (`+0x118`).
    pub band: Vec<Member>,
    /// Members lost on missions (`+0x128`): #241 may bring one back (`FUN_00455bf0`).
    pub lost: Vec<Member>,
    /// Next mission team: indices into `band` (`+0x1b4`).
    pub team: Vec<usize>,
    /// Action slots and skill ids from PC records in `profile.cpf`, keyed by PC profile index.
    pc_skills: HashMap<u32, Vec<u32>>,
    /// Action slots (+0x48) and base ammo (+0x54) by PC profile.
    pc_slots: HashMap<u32, ([u32; 3], [u16; 3])>,
    /// Starting experience by PC profile: section 3 `[+0x38, +0x36]` (`0x55bc90`) [bin].
    pc_base_exp: HashMap<u32, [i32; 2]>,
    /// The 13 Sherwood HQ production sectors (`campaign+0x78`, `RHSectorProduction`) **[bin]**.
    pub production: [ProductionSector; PRODUCTION_SECTOR_COUNT],
    /// Saved option, default on: give jobs to who stays behind ([`Campaign::auto_assign_camp_jobs`]) [eng].
    pub auto_jobs: bool,
    /// `(band index, sector)` given on the last departure, for the report [eng].
    pub auto_assigned: Vec<(usize, ProductionKind)>,
    pub production_report_ready: bool,
    /// "Select team" for the chosen mission (game flag +0x57, #173).
    pub prepare: bool,
    /// The last #241 brought back a lost member (`+0x1c0`, #261).
    pub flag_1c0: bool,
    /// Script campaign values (#195/#196, ids 0..19 = `FUN_00452030(id + 7)`).
    pub values: BTreeMap<i32, i32>,
    /// Money taken by `ConfiscateMoney` (#229 → `FUN_00450b60(1, n)`).
    pub money: i32,
    /// Last missions played, oldest first (`+0x188`), kept off the offer (`0x452c90`).
    pub history: Vec<String>,
    /// The current mission was won: side missions repeat, so `done` cannot say [eng].
    pub current_over: bool,
    /// Strategic missions lost (`0x456540(0)`); like a victory it satisfies `requires`.
    pub defeated: HashSet<String>,
    /// Coats of arms (campaign value 3, `+0xa0`) towards the active strategic mission.
    pub blazons: i32,
    /// Clovers held (campaign value 0, at most 10; `0x49fa20` uses one per lethal blow) [bin].
    pub clovers: i32,
    /// Relic indices `0..=6` in collection order, unchecked for duplicates (`campaign+0x84`, `0x456af0`) [bin];
    /// laid out on sector 12 (`0x580e80`).
    pub relics: Vec<u16>,
    /// The active strategic mission (`+0x180`, `FUN_00455f00`).
    pub strategic: Option<String>,
    /// Tactical missions offered through "Set an ambush" (`+0x164`), indices into `missions`.
    pub tactical: Vec<usize>,
    /// Price of the next coat of arms per strategic mission (offer entry +6; starts at +0x6c).
    pub price: HashMap<String, u16>,
    /// Last defence settled (`+0x1ac` id, `+0x1a8` won): the map shows [260] / [259] once.
    pub defence_result: Option<(String, bool)>,
    /// The team screen is turning merry men into coats of arms.
    pub sending_men: bool,
    /// Enemy soldiers alive / dead at mission end (campaign values 4, 5): they set the recruits.
    pub survivors: (u32, u32),
    /// Difficulty (settings +0x1c): 0 easy, 1 normal, 2 hard — bends the survivors share.
    pub difficulty: u8,
    /// The map shows the ambush list (`0x528560` result 1). Not saved.
    pub ambush_view: bool,
    /// Last map action result (coats won, men lost). Screen state, not saved **[eng]**.
    pub map_message: Option<String>,
}

/// What [`Campaign::send_men`] did (`FUN_005145b0`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SendReport {
    pub coats: i32,
    /// Members captured (to the lost list) and killed, by profile.
    pub captured: Vec<u32>,
    pub killed: Vec<u32>,
    /// Band indices (before the swap) of the men who left.
    pub members: Vec<usize>,
}

impl Campaign {
    pub fn new(missions: Vec<CampaignMission>, seed: u32) -> Campaign {
        let mut c = Campaign {
            missions,
            done: HashSet::new(),
            age: HashMap::new(),
            offer: Vec::new(),
            expired: HashSet::new(),
            failed: HashMap::new(),
            renown: 0,
            rng: Rand(seed),
            random_appearance: true,
            chosen: None,
            current: None,
            previous: None,
            level: None,
            band: vec![Member::new(0)],
            lost: Vec::new(),
            team: Vec::new(),
            pc_skills: HashMap::new(),
            pc_slots: HashMap::new(),
            pc_base_exp: HashMap::new(),
            production: ProductionKind::ALL.map(ProductionSector::new),
            auto_jobs: true,
            auto_assigned: Vec::new(),
            production_report_ready: false,
            prepare: false,
            flag_1c0: false,
            values: BTreeMap::new(),
            money: 0,
            current_over: false,
            history: Vec::new(),
            defeated: HashSet::new(),
            blazons: 0,
            clovers: 0,
            relics: Vec::new(),
            strategic: None,
            tactical: Vec::new(),
            price: HashMap::new(),
            defence_result: None,
            sending_men: false,
            survivors: (0, 0),
            difficulty: 1,
            ambush_view: false,
            map_message: None,
        };
        c.refresh();
        c
    }

    pub fn rng_state(&self) -> u32 {
        self.rng.0
    }

    pub fn set_rng_state(&mut self, state: u32) {
        self.rng.0 = state;
    }

    pub fn has_progress(&self) -> bool {
        !self.done.is_empty()
            || !self.expired.is_empty()
            || !self.failed.is_empty()
            || !self.age.is_empty()
            || self.renown > 0
            || self.chosen.is_some()
            || self.band.len() > 1
    }

    pub fn reset(&mut self, seed: u32) {
        let missions = std::mem::take(&mut self.missions);
        let random = self.random_appearance;
        let auto_jobs = self.auto_jobs;
        let pc_skills = std::mem::take(&mut self.pc_skills);
        let pc_slots = std::mem::take(&mut self.pc_slots);
        let pc_base_exp = std::mem::take(&mut self.pc_base_exp);
        *self = Campaign::new(missions, seed);
        self.random_appearance = random;
        self.auto_jobs = auto_jobs;
        // The PC skill and slot tables come from `profile.cpf`, not from progress (#170 / production).
        self.pc_skills = pc_skills;
        self.pc_slots = pc_slots;
        self.pc_base_exp = pc_base_exp;
        self.band = vec![self.new_member(0)];
        self.refresh();
    }

    pub fn load(gd: &crate::gamedata::GameData, seed: u32) -> Result<Campaign> {
        let d = gd.read(&["DATA", "Configuration", "profile.cpf"])?;
        let mut campaign = Campaign::new(parse_missions(&d).context("profile.cpf mission table")?, seed);
        let stats = crate::actions::stats::Stats::parse(&d).context("profile.cpf player skills")?;
        campaign.pc_skills = stats
            .pcs
            .iter()
            .filter_map(|pc| pc_index(&pc.rhs).map(|i| (i, pc.slots.iter().chain(&pc.skills).copied().filter(|&k| k != 0).collect())))
            .collect();
        campaign.pc_slots = stats
            .pcs
            .iter()
            .filter_map(|pc| pc_index(&pc.rhs).map(|i| (i, (pc.slots, pc.ammo))))
            .collect();
        campaign.pc_base_exp = stats
            .pcs
            .iter()
            .filter_map(|pc| pc_index(&pc.rhs).map(|i| (i, [i32::from(pc.melee_skill), i32::from(pc.ranged_skill)])))
            .collect();
        campaign.band = vec![campaign.new_member(0)];
        for mission in campaign.missions.iter_mut().filter(|m| m.playable() || m.file == HQ_FILE) {
            let level = gd
                .read(&["DATA", "Levels", &format!("{}.rhm", mission.file)])
                .with_context(|| format!("mission {} level data", mission.id))?;
            mission.starts = scot_starts(&level).with_context(|| format!("mission {} SCOT start points", mission.id))?;
            if mission.playable() {
                mission.deployment_count = u16::try_from(mission.starts.len()).context("too many SCOT deployment starts")?;
                mission.required_skills = scot_skills(&mission.starts);
            }
        }
        Ok(campaign)
    }

    pub fn by_id(&self, id: &str) -> Option<&CampaignMission> {
        self.missions.iter().find(|m| m.id == id)
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.missions.iter().position(|m| m.id == id)
    }

    pub fn by_file(&self, stem: &str) -> Option<&CampaignMission> {
        self.missions.iter().find(|m| m.file.eq_ignore_ascii_case(stem))
    }

    /// Entry state (+8) won or lost (`0x54c6f0`).
    pub fn resolved(&self, id: &str) -> bool {
        self.done.contains(id) || self.defeated.contains(id)
    }

    /// Merry men (non-hero members) in the band.
    pub fn merry_men(&self) -> usize {
        self.band.iter().filter(|m| !m.is_hero()).count()
    }

    /// `0x54c800` [c]: money, band size and level windows, required / excluded states; level 0xff passes. The HQ
    /// is never a candidate.
    pub fn eligible(&self, m: &CampaignMission) -> bool {
        let money = i64::from(self.money);
        let band = self.band.len();
        m.kind != MissionType::Headquarters
            && i64::from(m.window.0) <= money
            && (money <= i64::from(m.window.1) || m.window.1 == 200_000)
            && usize::from(m.band_window.0) <= band
            && band <= usize::from(m.band_window.1)
            && m.level_gate.is_none_or(|gate| match self.level {
                None => true,
                Some(l) => gate.get(usize::from(l)).is_some_and(|&f| f != 0),
            })
            && m.requires.iter().all(|r| self.resolved(r))
            && !m.excludes.iter().any(|x| self.resolved(x))
    }

    /// `0x456540(won)`: won sets level +0x60, lost +0x61 and drops the strategic coats [c].
    fn settle(&mut self, i: usize, won: bool) {
        let m = &self.missions[i];
        let (id, l) = (m.id.clone(), m.level_change[if won { 0 } else { 1 }]);
        if l != 0xff {
            // The final victory (+0x60 = 9 reaching level 9) moves on to the outro (WinMain 0x40b436).
            self.level = Some(if won && l == 9 { LEVEL_OUTRO } else { l });
        }
        if won {
            self.defeated.remove(&id);
            self.done.insert(id.clone());
        } else {
            self.done.remove(&id);
            self.defeated.insert(id.clone());
            if self.strategic.as_deref() == Some(id.as_str()) {
                self.blazons = 0;
            }
        }
        if self.missions[i].kind == MissionType::Defence {
            // +0x1ac / +0x1a8: the defence result shown on the map ([259] lost, [260] won).
            self.defence_result = Some((id, won));
        }
    }

    /// `0x4526f0` [c]: a story mission on its last turn is forced; an entry whose age reaches its lifetime leaves,
    /// and an unresolved strategic one is lost.
    fn filter_lifetime(&mut self, cand: &mut Vec<usize>) {
        if cand.len() < 2 {
            return;
        }
        let forced = cand.iter().copied().find(|&i| {
            let m = &self.missions[i];
            m.kind == MissionType::Story && u32::from(self.age.get(&m.id).copied().unwrap_or(0)) + 1 == u32::from(m.lifetime)
        });
        if let Some(f) = forced {
            for &i in cand.iter() {
                if i != f {
                    self.age.remove(&self.missions[i].id);
                }
            }
            *cand = vec![f];
            return;
        }
        let dropped: Vec<usize> =
            cand.iter().copied().filter(|&i| self.age.get(&self.missions[i].id).copied().unwrap_or(0) >= self.missions[i].lifetime).collect();
        for &i in &dropped {
            let id = self.missions[i].id.clone();
            self.age.remove(&id);
            if self.missions[i].kind.strategic() && !self.resolved(&id) {
                self.expired.insert(id);
                self.settle(i, false);
            }
        }
        cand.retain(|i| !dropped.contains(i));
    }

    /// `FUN_00452e70`: an obligatory candidate is then the only one.
    fn filter_obligatory(&self, cand: &mut Vec<usize>) {
        if cand.len() > 1
            && let Some(&o) = cand.iter().find(|&&i| self.missions[i].obligatory)
        {
            *cand = vec![o];
        }
    }

    /// `0x452c90`: recently played missions leave while at least two candidates remain.
    fn filter_recent(&mut self, cand: &mut Vec<usize>) {
        for id in self.history.clone().iter().rev() {
            if cand.len() < 2 {
                break;
            }
            if let Some(p) = cand.iter().position(|&i| &self.missions[i].id == id) {
                cand.remove(p);
                self.age.remove(id);
            }
        }
    }

    /// Appearance chance (+0x4e) of new candidates `which` selects (`0x452810`, `0x452a50`).
    fn filter_appearance(&mut self, cand: &mut Vec<usize>, which: impl Fn(&CampaignMission) -> bool) {
        if !self.random_appearance || cand.len() < 2 {
            return;
        }
        let mut kept = Vec::new();
        for &i in cand.iter() {
            let m = &self.missions[i];
            let fresh = self.age.get(&m.id).copied().unwrap_or(0) == 0;
            if which(m) && fresh && self.rng.next() % 101 > u32::from(m.chance) {
                continue;
            }
            kept.push(i);
        }
        if !kept.is_empty() {
            *cand = kept;
        }
    }

    /// `0x452d20`: one mission per location, the lowest priority number.
    fn filter_location(&mut self, cand: &mut Vec<usize>) {
        if cand.len() < 2 {
            return;
        }
        cand.sort_by(|&a, &b| {
            let (ma, mb) = (&self.missions[a], &self.missions[b]);
            ma.location.to_ascii_lowercase().cmp(&mb.location.to_ascii_lowercase()).then(ma.priority.cmp(&mb.priority))
        });
        let mut losers = Vec::new();
        cand.dedup_by(|b, a| {
            let same = self.missions[*a].location.eq_ignore_ascii_case(&self.missions[*b].location);
            if same {
                losers.push(*b);
            }
            same
        });
        for i in losers {
            self.age.remove(&self.missions[i].id);
        }
    }

    /// `0x455f00` [c]: the first attack / defence candidate becomes the active one (`+0x180`), the others leave;
    /// tactical ones go to the ambush list (`+0x164`), and without an active one they and attacks leave.
    fn split_strategic(&mut self, cand: &mut Vec<usize>) {
        let mut tactical = Vec::new();
        let active = if cand.len() >= 2 {
            let active = cand.iter().copied().find(|&i| self.missions[i].kind.strategic());
            cand.retain(|&i| match self.missions[i].kind {
                k if k.strategic() => Some(i) == active,
                MissionType::Tactical => {
                    if active.is_some() {
                        tactical.push(i);
                    }
                    false
                }
                _ => true,
            });
            active
        } else {
            cand.first().copied().filter(|&i| self.missions[i].kind.strategic())
        };
        self.tactical = tactical;
        self.strategic = active.map(|i| self.missions[i].id.clone());
        if let Some(i) = active {
            let m = &self.missions[i];
            self.price.entry(m.id.clone()).or_insert(m.strategy.price);
        }
    }

    /// Rebuild offer and ambush list (`0x451b70`, two passes) [c].
    pub fn refresh(&mut self) {
        let mut cand: Vec<usize> = (0..self.missions.len()).filter(|&i| self.eligible(&self.missions[i])).collect();
        // `0x451b26`: a strategic mission newly on offer is unresolved again; its coat price stays.
        for &i in &cand {
            if self.missions[i].kind.strategic() && !self.offer.contains(&i) {
                let id = &self.missions[i].id;
                self.done.remove(id);
                self.defeated.remove(id);
            }
        }
        self.filter_lifetime(&mut cand);
        self.filter_obligatory(&mut cand);
        self.filter_appearance(&mut cand, |m| m.kind.strategic());
        self.split_strategic(&mut cand);
        self.filter_recent(&mut cand);
        self.filter_appearance(&mut cand, |m| !m.kind.strategic());
        self.filter_location(&mut cand);
        // Second pass over the ambush list.
        let mut tac = std::mem::take(&mut self.tactical);
        self.filter_lifetime(&mut tac);
        self.filter_obligatory(&mut tac);
        self.filter_recent(&mut tac);
        self.filter_appearance(&mut tac, |_| true);
        self.filter_location(&mut tac);
        tac.sort_by_key(|&i| (self.missions[i].priority, i));
        self.tactical = tac;
        // Story first, then missions a pending story mission needs (transitively), then priority, so auto-play
        // follows the story.
        let mut gating: HashSet<&str> = HashSet::new();
        let mut todo: Vec<&str> = self
            .missions
            .iter()
            .filter(|m| m.kind == MissionType::Story && !self.resolved(&m.id))
            .flat_map(|m| m.requires.iter().map(String::as_str))
            .collect();
        while let Some(id) = todo.pop() {
            if self.resolved(id) || !gating.insert(id) {
                continue;
            }
            if let Some(m) = self.by_id(id) {
                todo.extend(m.requires.iter().map(String::as_str));
            }
        }
        let key = |i: usize| {
            let m = &self.missions[i];
            (m.kind != MissionType::Story, !gating.contains(m.id.as_str()), m.priority, i)
        };
        cand.sort_by_key(|&i| key(i));
        self.offer = cand;
    }

    /// `rand() % n`.
    pub(crate) fn random(&mut self, n: usize) -> usize {
        self.rng.next() as usize % n.max(1)
    }

    pub fn next(&self) -> Option<&CampaignMission> {
        self.offer.first().map(|&i| &self.missions[i])
    }

    /// The offered missions as map markers (`FUN_00527c00`).
    pub fn map_marks(&self) -> Vec<MapMark> {
        self.offer
            .iter()
            .map(|&i| {
                let m = &self.missions[i];
                let age = self.age.get(&m.id).copied().unwrap_or(0);
                MapMark { mission: i, location: m.location_id, age, last_turn: m.lifetime > 0 && age + 1 == m.lifetime }
            })
            .collect()
    }

    /// Pick on the map (`0x4560d0`, `0x5358d0` / `0x535910`): it leaves the offer and the others age by a turn
    /// (lifetime ≥ 1000 only on their first).
    pub fn choose(&mut self, idx: usize, prepare: bool) -> bool {
        // A defence has no level: it is settled on the map (coats of arms), never played.
        if !(self.offer.contains(&idx) || self.tactical.contains(&idx)) || !self.missions[idx].playable() {
            return false;
        }
        let ambush = self.tactical.contains(&idx);
        for &i in self.offer.iter().chain(ambush.then_some(&idx)) {
            let m = &self.missions[i];
            if i == idx {
                self.age.remove(&m.id);
            } else {
                let a = self.age.entry(m.id.clone()).or_default();
                if m.lifetime < 1000 || *a == 0 {
                    *a += 1;
                }
            }
        }
        self.offer.retain(|&i| i != idx);
        self.tactical.retain(|&i| i != idx);
        self.chosen = Some(self.missions[idx].id.clone());
        self.prepare = prepare;
        self.sending_men = false;
        self.team = self.default_team(idx);
        true
    }

    pub fn unchoose(&mut self) {
        if let Some(i) = self.chosen.take().and_then(|id| self.index_of(&id)) {
            if self.missions[i].kind == MissionType::Tactical && self.strategic.is_some() {
                self.tactical.insert(0, i);
            } else {
                self.offer.insert(0, i);
            }
        }
        self.sending_men = false;
        self.prepare = false;
        self.team.clear();
    }

    /// What to load next (`FUN_004539f0`). Moves `current` to `previous`.
    pub fn advance(&mut self) -> Destination {
        let dest = if let Some(i) = self.chosen.take().and_then(|id| self.index_of(&id)) {
            Destination::Mission(i)
        } else if self.outro_due() || self.level.is_some_and(|l| l >= LEVEL_OUTRO) {
            // WinMain `0x40b5a9`: level 10 loads the epilogue and sets 11, only with all relics (`0x40b5d6`); else
            // the campaign is over [bin].
            match self.missions.iter().position(|m| m.file.eq_ignore_ascii_case(OUTRO_FILE)) {
                Some(i) if self.outro_due() && self.relics.len() >= RELICS_FOR_EPILOGUE => {
                    self.level = Some(LEVEL_OVER);
                    self.offer.clear();
                    self.team = (0..self.band.len()).filter(|&b| self.band[b].is_hero()).collect();
                    Destination::Mission(i)
                }
                _ => {
                    self.level = Some(LEVEL_OVER);
                    Destination::Finished
                }
            }
        } else {
            self.refresh();
            match self.offer.as_slice() {
                [] if self.won() => Destination::Finished,
                &[only] if !self.missions[only].via_hq => {
                    // `FUN_00453b70`: the mission leaves the offer; `FUN_00455650`: the whole band goes.
                    self.age.remove(&self.missions[only].id);
                    self.offer.clear();
                    self.team = (0..self.band.len()).collect();
                    Destination::Mission(only)
                }
                _ => Destination::Hq,
            }
        };
        if dest == Destination::Finished {
            return dest;
        }
        self.previous = self.current.take();
        self.current_over = false;
        if let Destination::Mission(i) = dest {
            self.defence_result = None;
            self.production_report_ready = false;
            // Deploying heroes leave Sherwood production zones (`0x580520`: only PCs left in a zone produce).
            for &b in &self.team {
                for sec in &mut self.production {
                    sec.workers.retain(|&w| w != b);
                }
            }
            self.restock_team_from_production();
            // Members left behind get jobs unless placed (option); production on the way back uses the worker
            // lists.
            if self.previous.as_deref() == Some("HQ") {
                self.auto_assigned =
                    if self.auto_jobs { self.auto_assign_camp_jobs(self.missions[i].effort) } else { Vec::new() };
            }
            self.history.push(self.missions[i].id.clone());
            let n = self.history.len().saturating_sub(HISTORY_LEN);
            self.history.drain(..n);
        }
        self.current = Some(match dest {
            Destination::Mission(i) => self.missions[i].id.clone(),
            _ => "HQ".to_string(),
        });
        if dest == Destination::Hq {
            self.prepare = false;
            self.team.clear();
            // `ApplyProduction` (`0x50f8c9` → `0x580d20`) [bin] for the won previous mission.
            self.production_report_ready = self
                .previous
                .clone()
                .is_some_and(|prev| self.apply_production(&prev));
        }
        dest
    }

    /// Deployment team cap for the chosen mission (`chosen+0x72`, fallback 5: `0x56bfd4`/`0x56c05f`, `#174` `0x579300`,
    /// checked by `sherwood.scb` `Zone_de_deployement` `#163 >= #174`) [bin].
    pub fn team_cap(&self) -> usize {
        self.chosen
            .as_deref()
            .and_then(|id| self.by_id(id))
            .map_or(MAX_TEAM, |m| usize::from(m.deployment_count).max(1))
    }

    /// Default team for mission `idx`: its required PCs, then the other ready members, up to the mission's cap (`+0x72`).
    pub fn default_team(&self, idx: usize) -> Vec<usize> {
        let m = &self.missions[idx];
        let cap = usize::from(m.deployment_count).max(1);
        let mut team: Vec<usize> = Vec::new();
        for &p in &m.pcs {
            if let Some(b) = self.band.iter().position(|x| same_pc(x.profile, p)) {
                team.push(b);
            }
        }
        // Then one member per mission skill nobody brings yet (#170), ready before wounded [eng].
        for &s in &m.required_skills {
            let has = |b: usize| self.pc_skills.get(&self.band[b].profile).is_some_and(|k| has_skill(k, s));
            if team.len() < cap
                && !team.iter().any(|&b| has(b))
                && let Some(b) = (0..self.band.len())
                    .find(|&b| !team.contains(&b) && self.band[b].state == MemberState::Ready && has(b))
                    .or_else(|| (0..self.band.len()).find(|&b| !team.contains(&b) && has(b)))
            {
                team.push(b);
            }
        }
        for (b, x) in self.band.iter().enumerate() {
            if team.len() >= cap {
                break;
            }
            if !team.contains(&b) && x.state == MemberState::Ready {
                team.push(b);
            }
        }
        team
    }

    pub fn required(&self) -> Vec<u32> {
        self.chosen.as_deref().and_then(|id| self.by_id(id)).map(|m| m.pcs.clone()).unwrap_or_default()
    }

    pub fn required_skills(&self) -> Vec<u32> {
        self.chosen.as_deref().and_then(|id| self.by_id(id)).map(|m| m.required_skills.clone()).unwrap_or_default()
    }

    /// Skills the team lacks. `0x453cd0` never looks at health, so wounded members count [bin].
    pub fn missing_skills(&self) -> Vec<u32> {
        let Some(mission) = self.chosen.as_deref().and_then(|id| self.by_id(id)) else {
            return Vec::new();
        };
        mission
            .required_skills
            .iter()
            .copied()
            .filter(|&skill| !self.team.iter().any(|&b| self.member_has_skill(b, skill)))
            .collect()
    }

    /// Action slots and skills of PC profile `p` (`+0x48`, `+0x5c`), as #170 checks them.
    pub fn profile_skills(&self, p: u32) -> &[u32] {
        self.pc_skills.get(&p).map_or(&[], Vec::as_slice)
    }

    /// Band member `b`'s PC supplies mission skill `skill` (`FUN_004574b0`).
    pub fn member_has_skill(&self, b: usize, skill: u32) -> bool {
        self.band
            .get(b)
            .is_some_and(|m| self.pc_skills.get(&m.profile).is_some_and(|skills| has_skill(skills, skill)))
    }

    /// Required PCs of the chosen mission missing from the team (`FUN_00457480`).
    pub fn missing_required(&self) -> Vec<u32> {
        self.required()
            .into_iter()
            .filter(|&r| !self.team.iter().any(|&b| self.band.get(b).is_some_and(|x| same_pc(x.profile, r))))
            .collect()
    }

    /// Band member `b` is one of the chosen mission's required PCs.
    pub fn member_required(&self, b: usize) -> bool {
        self.band.get(b).is_some_and(|m| self.required().iter().any(|&r| same_pc(r, m.profile)))
    }

    /// Toggle member `b` in the team. Required PCs cannot leave ([301]); false when refused.
    pub fn toggle_member(&mut self, b: usize) -> bool {
        if b >= self.band.len() {
            return false;
        }
        // Converting men: only merry men, no team cap.
        if self.sending_men {
            if self.band[b].is_hero() {
                return false;
            }
            match self.team.iter().position(|&x| x == b) {
                Some(p) => {
                    self.team.remove(p);
                }
                None => self.team.push(b),
            }
            return true;
        }
        if let Some(p) = self.team.iter().position(|&x| x == b) {
            let prof = self.band[b].profile;
            if self.required().iter().any(|&r| same_pc(r, prof)) {
                return false;
            }
            self.team.remove(p);
            true
        } else if self.team.len() < self.team_cap() {
            self.team.push(b);
            true
        } else {
            false
        }
    }

    /// #170 (`0x453cd0`): a non-empty team with all required PCs and skills.
    pub fn team_complete(&self) -> bool {
        !self.team.is_empty() && self.missing_required().is_empty() && self.missing_skills().is_empty()
    }

    /// `.rhs` stems of the next mission team, for the SCOT start points ([`assign_team`]).
    pub fn team_rhs(&self) -> Vec<String> {
        self.team.iter().filter_map(|&b| self.band.get(b)).map(|m| m.rhs().to_string()).collect()
    }

    /// The team as `.rhs` stems in the order of the free start points of mission `m` for [`assign_team`], after its
    /// fixed heroes. A point takes a man with its skills (`0x454c00`): in each round over the points one that only
    /// a single man fits; when a round placed nobody, the first of several; then anybody (`0x454612..0x454956`)
    /// [bin].
    pub fn placed_team(&self, m: &CampaignMission) -> Vec<String> {
        let mut left: Vec<&Member> = self.team.iter().filter_map(|&b| self.band.get(b)).collect();
        let mut out = Vec::new();
        for hero in m.starts.iter().filter_map(|p| pc_index(crate::anim::scot_fixed_hero(p.fixed)?)) {
            if let Some(k) = left.iter().position(|x| same_pc(x.profile, hero)) {
                out.push(left.remove(k).rhs().to_string());
            }
        }
        let free: Vec<&StartPoint> = m.starts.iter().filter(|p| crate::anim::scot_fixed_hero(p.fixed).is_none()).collect();
        let mut at: Vec<Option<&Member>> = vec![None; free.len()];
        let fits = |x: &Member, p: &StartPoint| p.skills.iter().all(|&s| has_skill(self.profile_skills(x.profile), s));
        let mut several = false;
        while !left.is_empty() && at.contains(&None) {
            let mut placed = false;
            for (slot, p) in at.iter_mut().zip(&free).filter(|(slot, _)| slot.is_none()) {
                let fitting = left.iter().filter(|x| fits(x, p)).count();
                if fitting == 1 || (fitting > 1 && several) {
                    *slot = left.iter().position(|x| fits(x, p)).map(|k| left.remove(k));
                    (several, placed) = (false, true);
                }
            }
            if !placed && std::mem::replace(&mut several, true) {
                for slot in at.iter_mut().filter(|slot| slot.is_none()) {
                    *slot = (!left.is_empty()).then(|| left.remove(0));
                }
            }
        }
        out.extend(at.into_iter().map(|x| x.map_or(String::new(), |x| x.rhs().to_string())));
        out.extend(left.into_iter().map(|x| x.rhs().to_string()));
        while out.last().is_some_and(String::is_empty) {
            out.pop();
        }
        out
    }

    /// Arriving in Sherwood: whoever has no place there gets a free one at random and keeps it until he goes on a
    /// mission (`member+0x3c`, `0x454291..0x45455a`, `0x455332`) [bin]. Leaves the campaign's random numbers alone.
    pub fn place_band(&mut self) {
        let mut rng = Rand(self.rng.0 ^ 0x5bd1_e995);
        let points = self.by_file(HQ_FILE).map_or(0, |m| m.starts.len());
        let mut free: Vec<u16> = (0..points as u16).collect();
        for m in &mut self.band {
            match m.camp_spot.and_then(|s| free.iter().position(|&f| f == s)) {
                Some(k) => drop(free.remove(k)),
                None => m.camp_spot = None,
            }
        }
        for m in self.band.iter_mut().filter(|m| m.camp_spot.is_none()) {
            if !free.is_empty() {
                m.camp_spot = Some(free.remove(rng.next() as usize % free.len()));
            }
        }
    }

    /// The band in the order of the start points of Sherwood, for [`assign_team`]; in its own order in a save from
    /// before it had places.
    pub fn placed_band(&self) -> Vec<String> {
        if self.band.iter().all(|m| m.camp_spot.is_none()) {
            return self.band.iter().map(|m| m.rhs().to_string()).collect();
        }
        let points = self.band.iter().filter_map(|m| m.camp_spot).max().map_or(0, |s| usize::from(s) + 1);
        let mut out = vec![String::new(); points];
        for m in &self.band {
            if let Some(s) = m.camp_spot {
                out[usize::from(s)] = m.rhs().to_string();
            }
        }
        out
    }

    /// State for the script host of mission `stem` (see [`HqLink`]).
    pub fn hq_link(&self, stem: &str) -> HqLink {
        let in_hq = stem.eq_ignore_ascii_case(HQ_FILE);
        let chosen = self.chosen.as_deref().map_or(0, id_value);
        HqLink {
            in_hq,
            chosen,
            previous: self.previous.as_deref().map_or(0, id_value),
            hq_method: self
                .chosen
                .as_deref()
                .and_then(|id| self.by_id(id))
                .map_or(MAX_TEAM as i32, |mission| i32::from(mission.deployment_count)),
            team: if in_hq { self.team.clone() } else { Vec::new() },
            band_profiles: if in_hq { self.band.iter().map(|m| m.profile).collect() } else { Vec::new() },
            band_spots: if in_hq { self.band.iter().map(|m| m.camp_spot).collect() } else { Vec::new() },
            required: self.required(),
            required_skills: self.required_skills(),
            profile_skills: self.pc_skills.clone(),
            reserve: if in_hq { self.production.iter().filter(|s| s.kind.is_item()).map(|s| s.stock).collect() } else { Vec::new() },
            relics: if in_hq { self.relics.clone() } else { Vec::new() },
            ..Default::default()
        }
    }

    /// Take back a mission's scripted gang changes (#232, #241, #242, #165/#166, #196, #229). `heroes` = `(.rhs,
    /// dead)` of the deployed SCOT heroes in `apply_campaign_to_scene` order. Dead merry men are removed from the
    /// band (`RHPC::OnDie` `0x493c8b` → `FUN_00455b20`); surviving PCs (including KO'd/tied) keep their live health
    /// (`0x49f6a0`), clover-saved heroes having already been restored to 50 (`0x4e336b` → `0x4a05a0`), and only
    /// `send_men` (`0x51460b` → `0x455b80`) moves members to `lost` [bin].
    /// Returns `(profile, band index)` of members `AddPCToGang` created: a merry man always gets a fresh one
    /// (`0x4a1010`) [bin].
    pub fn absorb(
        &mut self,
        link: &HqLink,
        values: &HashMap<i32, i32>,
        money: i32,
        heroes: &[(String, bool)],
    ) -> Vec<(u32, usize)> {
        for (k, v) in values {
            self.values.insert(*k, *v);
        }
        self.money = self.money.saturating_add(money).max(0);
        if link.in_hq
            && let Some(left) = &link.reserve_left
        {
            // Leaving Sherwood recounts each item stock from the piles left (`0x580430`) [bin].
            for (sec, &n) in self.production.iter_mut().filter(|s| s.kind.is_item()).zip(left) {
                sec.stock = n;
            }
        }
        if link.in_hq {
            let mut team = Vec::new();
            for &b in &link.team {
                if b < self.band.len() && !team.contains(&b) {
                    team.push(b);
                }
            }
            self.team = team;
        } else {
            // Pair first, then remove: removing a dead merry man (`0x493c8b` → `0x455b20`) shifts band indices.
            let mut used = Vec::new();
            let mut dead = Vec::new();
            for (rhs, is_dead) in heroes {
                let Some(p) = pc_index(rhs) else { continue };
                let Some(b) = self.member_for_hero(p, &used) else { continue };
                used.push(b);
                if *is_dead && !self.band[b].is_hero() {
                    dead.push(b);
                }
            }
            dead.sort_unstable();
            for b in dead.into_iter().rev() {
                self.remove_band_member(b);
            }
        }
        let mut created = Vec::new();
        for &p in &link.gang_added {
            let merry_man = p >= FIRST_MERRY_MAN;
            if merry_man || !self.band.iter().any(|m| same_pc(m.profile, p)) {
                let m = self.new_member(p);
                created.push((p, self.band.len()));
                self.band.push(m);
            }
        }
        for &(i, a, b) in &link.recruits {
            self.recruit(i, a, b);
        }
        for &(p, a, b) in &link.experiences {
            if let Some(m) = self.band.iter_mut().find(|m| same_pc(m.profile, p)) {
                m.exp = [a, b];
            }
        }
        created
    }

    /// End state of a rescued TOTO PC onto its new member (`0x4a0f10`, `0x49f6a0`) [bin: same object; eng: 0-HP floor].
    pub fn absorb_joined_pc(&mut self, b: usize, hero: &crate::actions::Hero, exp: Option<crate::actions::stats::Experience>) {
        let Some(m) = self.band.get_mut(b) else { return };
        m.ammo = Some(hero.ammo);
        m.health = if hero.health <= 0 { 50 } else { hero.health.min(100) as u8 };
        m.name = hero.name.or(m.name);
        m.state = if m.health < 100 { MemberState::Wounded } else { MemberState::Ready };
        if let Some(e) = exp {
            m.set_experience(e);
        }
    }

    /// Rebuild the band of a v1 save from the won rescue missions' #232 heroes [eng].
    pub fn band_from_history(&mut self) {
        for (id, p) in [("SA", 4), ("SB", 5), ("SC", 2), ("SD", 3), ("SE", 6)] {
            if self.done.contains(id) && !self.band.iter().any(|m| same_pc(m.profile, p)) {
                let m = self.new_member(p);
                self.band.push(m);
            }
        }
    }

    /// A new member, experience from the profile record (`0x55bc90`) [bin].
    pub fn new_member(&self, p: u32) -> Member {
        let mut m = Member::new(p);
        if let Some(&e) = self.pc_base_exp.get(&p) {
            m.exp = e;
        }
        if !m.is_hero() {
            m.name = Some(self.free_name(self.band.len() + self.lost.len()));
        }
        m
    }

    /// A name nobody of the band has. It leaves the campaign's random numbers alone; `salt` varies it [eng].
    fn free_name(&self, salt: usize) -> ManName {
        random_name(self.rng.0 ^ (salt as u32).wrapping_mul(0x9e37_79b9), &self.names())
    }

    /// The names in use in the band and among the lost.
    pub fn names(&self) -> Vec<ManName> {
        self.band.iter().chain(&self.lost).filter_map(|m| m.name).collect()
    }

    /// Name the merry men of a save from before they had names.
    pub fn name_members(&mut self) {
        for i in 0..self.band.len() + self.lost.len() {
            let name = self.free_name(i);
            let m = match i.checked_sub(self.band.len()) {
                None => &mut self.band[i],
                Some(k) => &mut self.lost[k],
            };
            if !m.is_hero() && m.name.is_none() {
                m.name = Some(name);
            }
        }
    }

    /// Starting experience of PC profile `p` (`[0, 0]` without `profile.cpf`).
    pub fn base_experience(&self, p: u32) -> [i32; 2] {
        self.pc_base_exp.get(&p).copied().unwrap_or([0, 0])
    }

    /// `0x4524b0(i − 1)` [bin]: with lost members and an odd `rand()` one returns unchanged, else merry man `i −
    /// 1` (random when out of range) joins. Returns the band index.
    pub fn recruit_member(&mut self, i: i32) -> usize {
        let m = if !self.lost.is_empty() && self.rng.next() & 1 != 0 {
            let k = self.rng.next() as usize % self.lost.len();
            self.flag_1c0 = true;
            let mut m = self.lost.remove(k);
            m.health = 100;
            m.state = MemberState::Ready;
            m
        } else {
            let pool = PC_PROFILES.len() as u32 - FIRST_MERRY_MAN;
            let k = u32::try_from(i - 1).ok().filter(|&k| k < pool).unwrap_or_else(|| self.rng.next() % pool);
            self.new_member(FIRST_MERRY_MAN + k)
        };
        self.band.push(m);
        self.band.len() - 1
    }

    /// #241: [`Self::recruit_member`] with the script's levels.
    pub fn recruit(&mut self, i: i32, combat: i32, archery: i32) {
        let b = self.recruit_member(i);
        self.band[b].exp = [combat, archery];
    }

    /// Victory (`0x4e3260`): settle, then the coats of arms update when a strategic mission is active.
    pub fn complete(&mut self, id: &str) {
        let Some(i) = self.index_of(id) else { return };
        if self.current.as_deref() == Some(id) {
            self.current_over = true;
        }
        self.renown += 1;
        self.settle(i, true);
        // Recruits (`FUN_004524b0(0xffff)`: a lost member back, or a random merry man).
        self.flag_1c0 = false;
        for _ in 0..self.victory_recruits(i) {
            self.recruit_member(0x10000);
        }
        self.survivors = (0, 0);
        self.strategic_mission_end(i);
        self.refresh();
    }

    /// Recruits of a victory (`0x4e32bf..0x4e349f`) [c]: `lo + (hi − lo) × f`, `f` = share of soldiers spared,
    /// bent by difficulty.
    pub fn victory_recruits(&self, i: usize) -> u32 {
        let (alive, dead) = self.survivors;
        let f = if alive + dead == 0 { 0.0 } else { alive as f32 / (alive + dead) as f32 };
        let f = match self.difficulty {
            0 => 1.0 - (1.0 - f) * 0.5,
            2 => (1.0 - (1.0 - f) * 2.0).max(0.0),
            _ => f,
        };
        let (lo, hi) = self.missions[i].recruits;
        (f32::from(lo) + (f32::from(hi) - f32::from(lo)) * f) as u32
    }

    /// Mission-end branch of `0x514730` [c]: an ambush filling the coats wins the strategic mission, else they are
    /// capped at `goal − reserve`; a won attack empties them.
    fn strategic_mission_end(&mut self, i: usize) {
        let Some(s) = self.strategic.as_deref().and_then(|id| self.index_of(id)) else { return };
        let goal = i32::from(self.missions[s].strategy.goal);
        match self.missions[i].kind {
            MissionType::Tactical if self.blazons >= goal => {
                self.blazons = 0;
                self.settle(s, true);
                self.offer.retain(|&o| o != s);
                self.strategic = None;
            }
            MissionType::Tactical => self.blazons = self.blazons.min(self.missions[s].strategy.fillable()),
            MissionType::Attack if self.blazons >= goal => self.blazons = 0,
            _ => {}
        }
    }

    fn active(&self, idx: Option<usize>) -> Option<&CampaignMission> {
        let s = self.strategic.as_deref().and_then(|id| self.index_of(id))?;
        (idx.is_none_or(|i| i == s) && self.offer.contains(&s)).then(|| &self.missions[s])
    }

    /// The strategic mission on offer, if any (the map's coat-of-arms panel).
    pub fn active_strategic(&self) -> Option<usize> {
        self.active(None).and_then(|m| self.index_of(&m.id))
    }

    /// The story mission waiting only for money, and the amount.
    pub fn money_needed(&self) -> Option<(String, u32)> {
        self.missions
            .iter()
            .filter(|m| m.kind == MissionType::Story && m.playable() && !self.resolved(&m.id))
            .filter(|m| i64::from(m.window.0) > i64::from(self.money) && m.window.0 <= m.window.1)
            .filter(|m| m.requires.iter().all(|r| self.resolved(r)) && !m.excludes.iter().any(|x| self.resolved(x)))
            .min_by_key(|m| m.window.0)
            .map(|m| (m.id.clone(), m.window.0))
    }

    fn open_coats(&self, idx: usize) -> i32 {
        self.active(Some(idx)).map_or(0, |m| m.strategy.fillable() - self.blazons)
    }

    pub fn coat_price(&self, idx: usize) -> i32 {
        let m = &self.missions[idx];
        i32::from(self.price.get(&m.id).copied().unwrap_or(m.strategy.price))
    }

    /// Button 0x145 "convert merry men" (`FUN_00456190`) **[c]**; a defence with +0x70 = 0 has none.
    pub fn can_send_men(&self, idx: usize) -> bool {
        self.active(Some(idx)).is_some_and(|m| m.strategy.men_per_coat > 0 && self.merry_men() >= usize::from(m.strategy.men_per_coat))
            && self.open_coats(idx) > 0
    }

    /// Button 0x146 "buy a coat of arms" (`FUN_00456230`) **[c]**.
    pub fn can_buy(&self, idx: usize) -> bool {
        self.active(Some(idx)).is_some() && self.money >= self.coat_price(idx) && self.open_coats(idx) > 0
    }

    /// "Set an ambush" (`0x4561d0`) [c]: an ambush on offer, coats to win, and the mission still offered next
    /// turn.
    pub fn can_ambush(&self, idx: usize) -> bool {
        self.active(Some(idx)).is_some_and(|m| {
            let age = self.age.get(&m.id).copied().unwrap_or(0);
            m.kind == MissionType::Defence || u32::from(age) + 1 < u32::from(m.lifetime)
        }) && !self.tactical.is_empty()
            && self.open_coats(idx) > 0
            && !(self.missions[idx].kind == MissionType::Defence && self.missions[idx].strategy.men_per_coat == 0)
    }

    /// The ambush missions offered by "set an ambush", as map markers (`FUN_004562a0`).
    pub fn tactical_marks(&self) -> Vec<MapMark> {
        self.tactical
            .iter()
            .map(|&i| MapMark { mission: i, location: self.missions[i].location_id, age: 0, last_turn: false })
            .collect()
    }

    /// Buy a coat of arms (`0x525040`) [c]; the price rises by +0x6e.
    pub fn buy_coat(&mut self, idx: usize) -> bool {
        if !self.can_buy(idx) {
            return false;
        }
        let m = &self.missions[idx];
        let (id, step) = (m.id.clone(), m.strategy.price_step);
        self.money -= self.coat_price(idx);
        self.blazons += 1;
        let p = self.price.entry(id).or_insert(m.strategy.price);
        *p = p.saturating_add(step);
        self.settle_strategic();
        true
    }

    /// Open the team screen to convert merry men, needed ones preselected [eng].
    pub fn begin_send_men(&mut self, idx: usize) -> bool {
        if !self.can_send_men(idx) {
            return false;
        }
        let per = usize::from(self.missions[idx].strategy.men_per_coat);
        let need = usize::try_from(self.open_coats(idx)).unwrap_or(0) * per;
        self.team = (0..self.band.len()).filter(|&b| !self.band[b].is_hero()).take(need).collect();
        self.sending_men = true;
        self.prepare = true;
        true
    }

    /// `0x5145b0` + `0x455a70` [c]: each member sent is captured when `rand() % 200 < health`, else killed. Heroes
    /// never go [eng].
    pub fn send_men(&mut self) -> SendReport {
        let mut report = SendReport::default();
        self.sending_men = false;
        self.prepare = false;
        let Some(idx) = self.active_strategic() else {
            self.team.clear();
            return report;
        };
        let per = i32::from(self.missions[idx].strategy.men_per_coat).max(1);
        let mut men: Vec<usize> = self.team.iter().copied().filter(|&b| self.band.get(b).is_some_and(|m| !m.is_hero())).collect();
        self.team.clear();
        men.sort_unstable_by(|a, b| b.cmp(a));
        men.dedup();
        let coats = (i32::try_from(men.len()).unwrap_or(0) / per).min(self.open_coats(idx)).max(0);
        men.truncate(usize::try_from(coats * per).unwrap_or(0));
        report.members = men.clone();
        for b in men {
            let m = self.remove_band_member(b);
            if self.rng.next() % 200 < u32::from(m.health) {
                report.captured.push(m.profile);
                self.lost.push(m);
            } else {
                report.killed.push(m.profile);
            }
        }
        report.coats = coats;
        self.blazons += coats;
        self.settle_strategic();
        report
    }

    /// `0x514730` map branch [c]: a defence with its coats filled is won and leaves the offer.
    pub fn settle_strategic(&mut self) -> bool {
        let Some(s) = self.active_strategic().filter(|&s| self.missions[s].kind == MissionType::Defence) else { return false };
        let goal = i32::from(self.missions[s].strategy.goal);
        if self.blazons < goal {
            return false;
        }
        self.blazons -= goal;
        self.age.remove(&self.missions[s].id);
        self.settle(s, true);
        self.offer.retain(|&o| o != s);
        self.chosen = None;
        self.refresh();
        true
    }

    /// A turn with nothing played (auto-play, unsettled defence) [eng].
    pub fn pass_turn(&mut self) {
        for &i in &self.offer {
            let m = &self.missions[i];
            let a = self.age.entry(m.id.clone()).or_default();
            if m.lifetime < 1000 || *a == 0 {
                *a += 1;
            }
        }
        self.refresh();
    }

    /// `Outro.vid` is due; also for saves made before the outro rule.
    pub fn outro_due(&self) -> bool {
        self.level == Some(LEVEL_OUTRO) || (self.won() && self.level.is_none_or(|l| l < LEVEL_OUTRO))
    }

    /// Past the epilogue (`0x40b560`), or the story won without an epilogue record.
    pub fn over(&self) -> bool {
        let settled = self.current.as_deref().is_none_or(|id| self.done.contains(id) || id == "HQ");
        (self.level.is_some_and(|l| l >= LEVEL_OVER) && settled) || (self.won() && self.by_file(OUTRO_FILE).is_none())
    }

    pub fn complete_file(&mut self, stem: &str) -> bool {
        match self.by_file(stem).map(|m| m.id.clone()) {
            Some(id) => {
                self.complete(&id);
                true
            }
            None => false,
        }
    }

    /// Defeat by `.rhm` stem (`0x456540(0)`) [c].
    pub fn fail_file(&mut self, stem: &str) -> bool {
        match self.missions.iter().position(|m| m.file.eq_ignore_ascii_case(stem)) {
            Some(i) => {
                *self.failed.entry(self.missions[i].id.clone()).or_default() += 1;
                // Only strategic missions record the loss (others repeat).
                if self.missions[i].kind.strategic() {
                    self.settle(i, false);
                }
                true
            }
            None => false,
        }
    }

    /// Whether every story mission is done; for the epilogue see [`Self::outro_due`].
    pub fn won(&self) -> bool {
        self.missions.iter().filter(|m| m.kind == MissionType::Story && m.playable()).all(|m| self.done.contains(&m.id))
    }

    /// Play one turn like a player following the story (tests, `--campaign`); `None` when finished. A defence is
    /// settled first; wins bring [`AUTOPLAY_LOOT`], ambushes a coat [eng].
    pub fn autoplay_turn(&mut self) -> Option<String> {
        let idx = match self.advance() {
            Destination::Mission(i) => i,
            Destination::Finished => return None,
            Destination::Hq => {
                let mut pick = None;
                for _ in 0..64 {
                    self.autoplay_strategy();
                    pick = self.autoplay_pick();
                    if pick.is_some() || self.offer.is_empty() {
                        break;
                    }
                    self.pass_turn();
                }
                let pick = pick?;
                self.choose(pick, true);
                match self.advance() {
                    Destination::Mission(i) => i,
                    _ => return None,
                }
            }
        };
        let id = self.missions[idx].id.clone();
        if self.missions[idx].kind == MissionType::Tactical && self.strategic.is_some() {
            self.blazons += 1;
        }
        self.money += AUTOPLAY_LOOT;
        self.survivors = (self.team.len() as u32, 0);
        self.autoplay_relics(idx);
        self.complete(&id);
        Some(self.missions[idx].file.clone())
    }

    /// Auto-play: a won mission's relic (the one [`RELIC_MISSIONS`] places there) is picked up [eng].
    pub fn autoplay_relics(&mut self, idx: usize) {
        let file = &self.missions[idx].file;
        if let Some(r) = RELIC_MISSIONS.iter().position(|m| m.eq_ignore_ascii_case(file))
            && !self.relics.contains(&(r as u16))
        {
            self.relics.push(r as u16);
        }
    }

    /// Relics of the relic missions already won (saves before v6) [eng].
    pub fn relics_from_history(&mut self) {
        for (r, file) in RELIC_MISSIONS.iter().enumerate() {
            let won = self.missions.iter().any(|m| m.file.eq_ignore_ascii_case(file) && self.done.contains(&m.id));
            if won && !self.relics.contains(&(r as u16)) {
                self.relics.push(r as u16);
            }
        }
    }

    fn autoplay_strategy(&mut self) {
        while let Some(s) = self.active_strategic().filter(|&s| self.missions[s].kind == MissionType::Defence) {
            if self.buy_coat(s) {
                continue;
            }
            if self.begin_send_men(s) {
                self.send_men();
                continue;
            }
            break;
        }
    }

    /// Remove band member `b`, keeping `team`, `production[*].workers` and `auto_assigned` indices valid.
    fn remove_band_member(&mut self, b: usize) -> Member {
        let m = self.band.remove(b);
        let keep = |x: &mut usize| {
            let removed = *x == b;
            if *x > b {
                *x -= 1;
            }
            !removed
        };
        self.team.retain_mut(keep);
        for sec in &mut self.production {
            sec.workers.retain_mut(keep);
        }
        self.auto_assigned.retain_mut(|(x, _)| keep(x));
        m
    }

    /// Carries a bow, so may train archery (`0x580940`, `0x58114e`) [bin].
    pub fn member_can_archery(&self, b: usize) -> bool {
        let Some(m) = self.band.get(b) else { return false };
        if let Some((slots, _)) = self.pc_slots.get(&m.profile) {
            slots.contains(&1)
        } else if let Some(skills) = self.pc_skills.get(&m.profile) {
            skills.contains(&1)
        } else {
            matches!(m.profile, 0 | 1 | 6 | 7)
        }
    }

    /// Assign to a sector or unassign (`0x580940`) [bin]: no workers on `Trophies`, `Archery` needs a bow.
    pub fn assign_production(&mut self, b: usize, kind: Option<ProductionKind>) -> bool {
        if b >= self.band.len() {
            return false;
        }
        if let Some(k) = kind {
            if k == ProductionKind::Trophies || (k == ProductionKind::Archery && !self.member_can_archery(b)) {
                return false;
            }
        }
        for sec in &mut self.production {
            sec.workers.retain(|&w| w != b);
        }
        if let Some(k) = kind {
            self.production[k.index()].workers.push(b);
        }
        true
    }

    pub fn member_production_zone(&self, b: usize) -> Option<ProductionKind> {
        self.production.iter().find(|s| s.workers.contains(&b)).map(|s| s.kind)
    }

    /// Sector rates and spawn points from `sherwood.scb` #199 / #200 [bin].
    pub fn sync_production_zones(&mut self, zones: &BTreeMap<i32, (u32, i32, Vec<u32>)>) {
        for (&idx, &(_, rate, ref pts)) in zones {
            let Ok(i) = usize::try_from(idx) else { continue };
            let Some(sec) = self.production.get_mut(i) else { continue };
            if rate > 0 {
                sec.rate = rate.min(i32::from(u16::MAX)) as u16;
            }
            if !pts.is_empty() {
                sec.spawn_points = pts.len().min(usize::from(u16::MAX)) as u16;
            }
        }
    }

    /// `ApplyProduction` (`0x580d20`) [bin], when `prev_mission_id` was won and has effort > 0:
    /// - sectors 0..=8 (`0x581020`): `trunc(effort * workers * leader * rate * 0.001)`, leader 1.5, stock capped
    /// at `spawn_points * 5`;
    /// - 9, 10 (`0x5810c0`): `trunc(effort * leader * rate * 0.01)` XP, leader 2.0, to archery (bow only) /
    /// combat;
    /// - 11 (`0x581180`): the same with leader 1.5 (Tuck) heals each worker.
    /// Returns whether any sector did something.
    pub fn apply_production(&mut self, prev_mission_id: &str) -> bool {
        let band_len = self.band.len();
        for sec in &mut self.production {
            sec.workers.retain(|&w| w < band_len);
            sec.last_produced = 0;
        }
        let Some(effort) = self
            .done
            .contains(prev_mission_id)
            .then(|| self.by_id(prev_mission_id).map(|m| m.effort))
            .flatten()
            .filter(|&e| e > 0)
        else {
            return false;
        };

        let mut any_activity = false;
        for idx in 0..PRODUCTION_SECTOR_COUNT {
            let kind = self.production[idx].kind;
            let workers: Vec<usize> = self.production[idx].workers.clone();
            if workers.is_empty() {
                continue;
            }
            let rate = self.production[idx].rate;
            let leader = self.production[idx].leader_in_sector(&self.band).is_some();
            match kind {
                item if item.is_item() => {
                    let mult = if leader { 1.5f64 } else { 1.0f64 };
                    let produced = (f64::from(effort) * (workers.len() as f64) * mult * (f64::from(rate) * 0.001))
                        .trunc()
                        .clamp(0.0, f64::from(u16::MAX)) as u16;
                    let sec = &mut self.production[idx];
                    let produced = if self.auto_jobs {
                        produced.min(AUTO_STOCK_LIMIT.saturating_sub(sec.stock))
                    } else {
                        produced
                    };
                    sec.last_produced = produced;
                    let raw_stock = sec.stock.saturating_add(produced);
                    let cap = sec.capacity();
                    sec.reserve_full = cap > 0 && raw_stock >= cap;
                    sec.stock = if cap > 0 { raw_stock.min(cap) } else { raw_stock };
                    if produced > 0 {
                        any_activity = true;
                    }
                }
                ProductionKind::Archery | ProductionKind::Combat => {
                    let archery = kind == ProductionKind::Archery;
                    let mult = if leader { 2.0 } else { 1.0 };
                    let xp = (f64::from(effort) * mult * (f64::from(rate) * 0.01)).trunc().max(0.0) as u32;
                    self.production[idx].last_produced = xp.min(u32::from(u16::MAX)) as u16;
                    for &b in &workers {
                        if !archery || self.member_can_archery(b) {
                            self.band[b].add_experience(usize::from(archery), xp);
                        }
                    }
                    any_activity = true;
                }
                ProductionKind::Healing => {
                    let mult = if leader { 1.5f64 } else { 1.0f64 };
                    let heal = (f64::from(effort) * mult * (f64::from(rate) * 0.01)).trunc().max(0.0) as i32;
                    self.production[idx].last_produced = heal.min(i32::from(u16::MAX)) as u16;
                    for &b in &workers {
                        self.band[b].heal(heal);
                    }
                    any_activity = true;
                }
                _ => {} // Trophies
            }
        }
        any_activity
    }

    /// Refill the team's slot charges from the reserve (`0x49d5e0`); meat (14) draws from sector 13. Returns items
    /// drawn.
    pub fn restock_team_from_production(&mut self) -> u32 {
        let mut drawn = 0u32;
        let team = self.team.clone();
        for b in team {
            let Some(profile) = self.band.get(b).map(|m| m.profile) else { continue };
            let Some(&(slots, base_ammo)) = self.pc_slots.get(&profile) else { continue };
            let mut ammo = self.band[b]
                .ammo
                .unwrap_or_else(|| base_ammo.map(|a| max_slot_ammo(a, self.difficulty)));
            for s in 0..3 {
                let cap = max_slot_ammo(base_ammo[s], self.difficulty);
                if ammo[s] >= cap {
                    continue;
                }
                let item = if slots[s] == 14 { 13 } else { slots[s] };
                let Some(kind) = ProductionKind::from_item_id(item) else { continue };
                let sec = &mut self.production[kind.index()];
                let take = (cap - ammo[s]).min(sec.stock);
                if take > 0 {
                    ammo[s] += take;
                    sec.stock -= take;
                    let c = sec.capacity();
                    sec.reserve_full = c > 0 && sec.stock >= c;
                    drawn += u32::from(take);
                }
            }
            self.band[b].ammo = Some(ammo);
        }
        drawn
    }

    /// Member a deployed hero stands for: team first, then the band, skipping `used`.
    pub fn member_for_hero(&self, p: u32, used: &[usize]) -> Option<usize> {
        self.team
            .iter()
            .copied()
            .chain(0..self.band.len())
            .find(|&b| !used.contains(&b) && self.band.get(b).is_some_and(|m| same_pc(m.profile, p)))
    }

    /// Member a Sherwood hero stands for: the camp holds the band in order (`GameFlow::team_for_load`).
    pub fn hq_member_for_hero(&self, p: u32, used: &[usize]) -> Option<usize> {
        (0..self.band.len()).find(|&b| !used.contains(&b) && same_pc(self.band[b].profile, p))
    }

    /// Production report snapshot (`0x5a1c30`, `0x5a1900`) [bin].
    fn planned_items(&self, k: ProductionKind, workers: usize, leader: bool, effort: u16) -> u32 {
        let mult = if leader { 1.5f64 } else { 1.0 };
        (f64::from(effort) * workers as f64 * mult * f64::from(self.production[k.index()].rate) * 0.001).trunc().max(0.0) as u32
    }

    /// The member's training level: its best skill (archery only for bow users).
    pub(crate) fn training_level(&self, b: usize) -> i32 {
        let m = &self.band[b];
        if self.member_can_archery(b) { m.exp[0].max(m.exp[1]) } else { m.exp[0] }
    }

    /// Keep placements unless the item has reached the automatic limit. Heal the wounded,
    /// assign specialists, then send those above the
    /// band's median skill → training in their best (archery needs a bow, the other when maxed); the rest → the
    /// emptiest item reserve relative to its cap (leaders to their own), else combat training. No cap per zone
    /// (`0x580cf4`) [bin]. Returns the jobs.
    pub fn auto_assign_camp_jobs(&mut self, effort: u16) -> Vec<(usize, ProductionKind)> {
        let mut out = Vec::new();
        let mut free = Vec::new();
        for b in 0..self.band.len() {
            if self.team.contains(&b) {
                continue;
            }
            match self.member_production_zone(b) {
                None => free.push(b),
                Some(k) if k.is_item() && self.production[k.index()].stock >= AUTO_STOCK_LIMIT => {
                    let job = if self.band[b].health < 100 { ProductionKind::Healing } else { ProductionKind::Combat };
                    out.push((b, job));
                }
                _ => {}
            }
        }
        // 1. Infirmary.
        free.retain(|&b| {
            let wounded = self.band[b].health < 100;
            if wounded {
                out.push((b, ProductionKind::Healing));
            }
            !wounded
        });
        // Reserve a leader before training or a general worker can take the station.
        free.retain(|&b| {
            let station = ProductionKind::ALL.into_iter().find(|&k| {
                let sec = &self.production[k.index()];
                k.is_item() && k.leader_profile().is_some_and(|p| same_pc(self.band[b].profile, p))
                    && sec.leader_in_sector(&self.band).is_none()
                    && u32::from(sec.stock) + self.planned_items(k, sec.workers.len(), false, effort)
                        < u32::from(sec.capacity().min(AUTO_STOCK_LIMIT))
            });
            if let Some(k) = station {
                self.assign_production(b, Some(k));
                out.push((b, k));
            }
            station.is_none()
        });
        // 2. Training for the stronger half.
        let mut levels: Vec<i32> = (0..self.band.len()).map(|b| self.training_level(b)).collect();
        levels.sort_unstable();
        let median = levels.get(levels.len() / 2).copied().unwrap_or(0);
        free.retain(|&b| {
            if self.training_level(b) <= median {
                return true;
            }
            let [fight, bow] = self.band[b].exp;
            let archer = self.member_can_archery(b);
            let job = if archer && bow >= fight && bow < 100 {
                Some(ProductionKind::Archery)
            } else if fight < 100 {
                Some(ProductionKind::Combat)
            } else if archer && bow < 100 {
                Some(ProductionKind::Archery)
            } else {
                None
            };
            if let Some(k) = job {
                out.push((b, k));
            }
            job.is_none()
        });
        for &(b, k) in &out {
            self.assign_production(b, Some(k));
        }
        // 3. Item workplaces.
        let items: Vec<ProductionKind> =
            ProductionKind::ALL.into_iter().filter(|k| k.is_item() && self.production[k.index()].capacity() > 0).collect();
        for b in free {
            let room = |c: &Campaign, k: ProductionKind, extra: Option<usize>| -> (u32, u32) {
                let sec = &c.production[k.index()];
                let mut n = sec.workers.len();
                let mut leader = sec.leader_in_sector(&c.band).is_some();
                if let Some(x) = extra {
                    n += 1;
                    leader |= k.leader_profile().is_some_and(|p| same_pc(c.band[x].profile, p));
                }
                let made = u32::from(sec.stock) + c.planned_items(k, n, leader, effort);
                let cap = u32::from(sec.capacity().min(AUTO_STOCK_LIMIT));
                (made.min(cap), cap)
            };
            let open: Vec<ProductionKind> = items
                .iter()
                .copied()
                .filter(|&k| {
                    let (now, cap) = room(self, k, None);
                    now < cap
                })
                .collect();
            let own = open.iter().copied().find(|k| k.leader_profile().is_some_and(|p| same_pc(self.band[b].profile, p)));
            // Emptiest reserve relative to its cap after the trip, counting this member in.
            let pick = own.or_else(|| {
                open.iter().copied().min_by(|&a, &k| {
                    let ((na, ca), (nk, ck)) = (room(self, a, Some(b)), room(self, k, Some(b)));
                    (u64::from(na) * u64::from(ck)).cmp(&(u64::from(nk) * u64::from(ca)))
                })
            });
            let job = pick.or_else(|| (self.band[b].exp[0] < 100).then_some(ProductionKind::Combat));
            if let Some(k) = job {
                self.assign_production(b, Some(k));
                out.push((b, k));
            }
        }
        out
    }

    pub fn production_report(&self, total_score: i32, spared_pct: u32, total_duration_secs: u32) -> ProductionReport {
        let mut items = Vec::new();
        let mut activities = Vec::new();
        for sec in &self.production {
            let leader = sec.leader_in_sector(&self.band);
            if sec.kind.is_item() {
                if sec.last_produced > 0 {
                    items.push(ProductionItemEntry {
                        kind: sec.kind,
                        produced: sec.last_produced,
                        stock: sec.stock,
                        workers: sec.workers.len(),
                        leader,
                        reserve_full: sec.reserve_full,
                    });
                }
            } else if matches!(sec.kind, ProductionKind::Archery | ProductionKind::Combat | ProductionKind::Healing)
                && !sec.workers.is_empty()
            {
                let men = sec.workers.len().saturating_sub(usize::from(leader.is_some()));
                activities.push(ProductionActivityEntry {
                    kind: sec.kind,
                    men,
                    leader,
                    amount: u32::from(sec.last_produced),
                });
            }
        }
        let mut auto_jobs: Vec<(ProductionKind, Vec<u32>)> = Vec::new();
        for &(b, k) in &self.auto_assigned {
            let Some(m) = self.band.get(b) else { continue };
            match auto_jobs.iter_mut().find(|(j, _)| *j == k) {
                Some((_, who)) => who.push(m.profile),
                None => auto_jobs.push((k, vec![m.profile])),
            }
        }
        // Infirmary, training, then the item workplaces in sector order.
        auto_jobs.sort_by_key(|(k, _)| if k.is_item() { k.index() as i32 } else { -(k.index() as i32) });
        ProductionReport { items, activities, total_score, spared_pct, total_duration_secs, auto_jobs }
    }

    /// Auto-play's map pick: the first playable marker, else an ambush for the active strategic
    /// mission.
    fn autoplay_pick(&self) -> Option<usize> {
        if let Some(s) = self.active_strategic().filter(|&s| self.missions[s].kind == MissionType::Defence)
            && self.can_ambush(s)
            && self.offer.first() == Some(&s)
        {
            return self.tactical.iter().copied().find(|&i| self.missions[i].playable());
        }
        self.map_marks().iter().map(|mk| mk.mission).find(|&i| self.missions[i].playable())
    }
}

/// Money a won mission brings in auto-play (`autoplay_turn`, `rhsmoke --campaign`) **[eng]**.
pub const AUTOPLAY_LOOT: i32 = 10_000;

#[cfg(test)]
mod tests {
    use super::*;
    use ProductionKind::*;
    use crate::gamedata::test_game_data;

    #[test]
    fn parses_mission_table_and_follows_the_story() {
        let gd = game_data!();
        let d = gd.read(&["DATA", "Configuration", "profile.cpf"]).unwrap();
        let ms = parse_missions(&d).unwrap();
        assert_eq!(ms.len(), 63);
        assert_eq!(ms[0].id, "HQ");
        let ha = ms.iter().find(|m| m.id == "HA").unwrap();
        assert_eq!(ha.file, "H01_Lin_VL");
        assert!(ha.obligatory && ha.kind == MissionType::Story);
        let ez = ms.iter().find(|m| m.id == "EZ").unwrap();
        assert_eq!((ez.file.as_str(), ez.requires.as_slice()), ("EmbTut_FoC_EC", &["SA".to_string()][..]));
        assert_eq!(ms.iter().find(|m| m.id == "HI").unwrap().music[0], "Nottingham_D");
        // +0x88 is filled from the level's SCOT records ([`scot_skills`]), not the table.
        assert!(ms.iter().all(|m| m.required_skills.is_empty()));
        for m in ms.iter().filter(|m| m.playable()) {
            assert!(gd.find(&["DATA", "Levels", &format!("{}.rhm", m.file)]).is_some(), "{}", m.file);
        }

        let mut c = Campaign::new(ms, 1);
        c.random_appearance = false;
        assert_eq!(c.next().unwrap().file, "H01_Lin_VL");
        c.complete("HA");
        assert_eq!(c.next().unwrap().file, "S01_Not_VL");
        c.complete("SA");
        // The tutorial ambush is obligatory once Stuteley is saved.
        assert_eq!(c.next().unwrap().file, "EmbTut_FoC_EC");
        c.money = AUTOPLAY_LOOT;
        c.complete("EZ");
        let offer: Vec<&str> = c.offer.iter().map(|&i| c.missions[i].file.as_str()).collect();
        assert!(offer.contains(&"H02_Not_EC") && offer.contains(&"S02_Lei_MP"), "{offer:?}");
        let mut played = vec!["H01_Lin_VL", "S01_Not_VL", "EmbTut_FoC_EC"].into_iter().map(String::from).collect::<Vec<_>>();
        c.random_appearance = true;
        for _ in 0..200 {
            let Some(f) = c.autoplay_turn() else { break };
            played.push(f);
            if c.won() {
                break;
            }
        }
        assert!(c.won(), "story not finished: {played:?}");
        assert!(played.contains(&"H12_Not_MP".to_string()), "{played:?}");
    }

    #[test]
    fn campaign_map_turns_reach_h12() {
        let gd = game_data!();
        let mut c = Campaign::load(&gd, 7).unwrap();
        let ha = c.by_id("HA").unwrap();
        let ha_level = gd.read(&["DATA", "Levels", &format!("{}.rhm", ha.file)]).unwrap();
        let ha_starts = crate::anim::scot_last_bytes(&ha_level).unwrap();
        assert!(!ha_starts.is_empty());
        assert_eq!(usize::from(ha.deployment_count), ha_starts.len());
        // H01 and S01 are loaded directly (byte +0x38 = 0, the only offer).
        assert_eq!(c.advance(), Destination::Mission(c.index_of("HA").unwrap()));
        assert_eq!(c.team_rhs(), vec!["RobinHood"]);
        c.complete("HA");
        assert_eq!(c.advance(), Destination::Mission(c.index_of("SA").unwrap()));
        assert_eq!(c.previous.as_deref(), Some("HA"));
        // S01 rescues Stuteley (#232).
        let link = HqLink { gang_added: vec![4], ..Default::default() };
        c.absorb(&link, &HashMap::new(), 0, &[]);
        c.complete("SA");
        assert_eq!(c.advance(), Destination::Hq);
        assert_eq!(c.current.as_deref(), Some("HQ"));
        let marks = c.map_marks();
        assert_eq!(marks.len(), 1);
        assert_eq!((c.missions[marks[0].mission].id.as_str(), marks[0].location), ("EZ", 3));
        let hq = c.hq_link(HQ_FILE);
        assert!(hq.in_hq && hq.chosen == 0 && hq.hq_method == MAX_TEAM as i32);
        assert!(c.choose(marks[0].mission, true));
        assert_eq!(c.hq_link(HQ_FILE).chosen, id_value("EZ"));
        assert_eq!(
            c.hq_link(HQ_FILE).hq_method,
            i32::from(c.by_id("EZ").unwrap().deployment_count)
        );
        assert_eq!(c.team_rhs(), vec!["RobinHood", "Stuteley"]);
        assert!(c.team_complete());
        // Robin is required (+0x78 = [0]): he cannot leave the team.
        assert!(!c.toggle_member(0));
        assert!(c.toggle_member(1) && c.team_rhs() == vec!["RobinHood"]);
        assert_eq!(c.advance(), Destination::Mission(c.index_of("EZ").unwrap()));
        c.complete("EZ");
        // From here on: HQ, map pick (story first), mission — until the Sheriff falls.
        let mut played = Vec::new();
        let mut hq_visits = 0;
        for _ in 0..200 {
            match c.advance() {
                Destination::Finished => break,
                Destination::Hq => {
                    hq_visits += 1;
                    let marks = c.map_marks();
                    assert!(!marks.is_empty());
                    // Every offered mission sits on its own map slot.
                    let mut locs: Vec<u32> = marks.iter().map(|m| m.location).collect();
                    locs.dedup();
                    assert!(locs.iter().all(|&l| (1..=9).contains(&l) && l != HQ_LOCATION));
                    // The rescue scripts' #232 AddPCToGang (no scripts run here).
                    c.band_from_history();
                    let mut pick = None;
                    for _ in 0..64 {
                        c.autoplay_strategy();
                        pick = c.autoplay_pick();
                        if pick.is_some() {
                            break;
                        }
                        c.pass_turn();
                    }
                    assert!(c.choose(pick.unwrap(), true));
                    assert!(c.team_complete(), "{:?} missing {:?}", c.chosen, c.missing_skills());
                }

                Destination::Mission(i) => {
                    if c.missions[i].kind == MissionType::Tactical && c.strategic.is_some() {
                        c.blazons += 1;
                    }
                    c.money += AUTOPLAY_LOOT;
                    c.survivors = (c.team.len() as u32, 0);
                    c.autoplay_relics(i);
                    let id = c.missions[i].id.clone();
                    played.push(c.missions[i].file.clone());
                    c.complete(&id);
                    if c.won() {
                        break;
                    }
                }
            }
        }
        assert!(c.won(), "{played:?}");
        assert!(played.last().is_some_and(|f| f == "H12_Not_MP"), "{played:?}");
        assert!(hq_visits >= 10);
        // H12: outro (level 10), epilogue (11), over.
        assert_eq!(c.level, Some(LEVEL_OUTRO));
        assert!(c.outro_due() && !c.over());
        // Every relic mission is on the story path: the epilogue is open (0x40b5d6).
        assert_eq!(c.relics.len(), RELICS_FOR_EPILOGUE, "{:?}", c.relics);
        // Without all seven relics the campaign ends after the outro movie.
        let mut short = c.clone();
        short.relics.pop();
        assert_eq!(short.advance(), Destination::Finished);
        assert_eq!(short.level, Some(LEVEL_OVER));
        let ey = c.missions.iter().position(|m| m.file == OUTRO_FILE).unwrap();
        assert_eq!(c.advance(), Destination::Mission(ey));
        assert!(!c.team.is_empty() && c.team.iter().all(|&b| c.band[b].is_hero()));
        assert!(!c.over());
        c.complete("EY");
        assert!(c.over());
        assert_eq!(c.advance(), Destination::Finished);
        assert_eq!(c.level, Some(LEVEL_OVER));
    }

    #[test]
    fn hq_team_valid_checks_required_skills_and_robin_alias() {
        let link = HqLink {
            team: vec![0, 1],
            band_profiles: vec![1, 4],
            required: vec![0],
            required_skills: vec![23],
            profile_skills: HashMap::from([(4, vec![21, 22, 23, 24])]),
            ..Default::default()
        };
        assert!(link.team_valid());

        let missing_skill = HqLink {
            required_skills: vec![25],
            ..link.clone()
        };
        assert!(!missing_skill.team_valid());

        let missing_required_pc = HqLink {
            required: vec![7],
            ..link
        };
        assert!(!missing_required_pc.team_valid());
    }

    fn skill_mission(gd: &crate::gamedata::GameData, skill: u32) -> Campaign {
        let mut c = Campaign::load(gd, 1).unwrap();
        let mut mission = c.missions[0].clone();
        mission.id = "ZZ".into();
        mission.pcs.clear();
        mission.required_skills = vec![skill];
        c.missions.push(mission);
        c
    }

    #[test]
    fn mission_team_requires_decoded_profile_skills() {
        let mut c = skill_mission(&game_data!(), 26);
        c.chosen = Some("ZZ".into());
        c.band = vec![Member::new(0), Member::new(9)];
        c.team = vec![0];
        assert_eq!(c.missing_skills(), vec![26]);
        assert!(!c.team_complete());
        c.team.push(1);
        assert!(c.missing_skills().is_empty());
        assert!(c.team_complete());
    }

    #[test]
    fn wounded_member_still_supplies_skills_and_joins_the_default_team() {
        // A wounded member still counts (`0x453cd0`).
        let mut c = skill_mission(&game_data!(), 23);
        let zz = c.missions.len() - 1;
        c.band = vec![Member::new(0), Member::new(7), Member::new(9)];
        c.band[0].health = 50;
        c.band[0].state = MemberState::Wounded;
        assert!(!c.member_has_skill(1, 23) && !c.member_has_skill(2, 23), "only Robin searches");
        c.chosen = Some("ZZ".into());
        c.team = c.default_team(zz);
        assert!(c.team.contains(&0), "the wounded searcher is picked: {:?}", c.team);
        assert!(c.missing_skills().is_empty() && c.team_complete());
        c.team.retain(|&b| b != 0);
        assert_eq!(c.missing_skills(), vec![23]);
        assert_eq!(skill_name(23), "Search");
        assert_eq!((skill_icon_frame(23), skill_icon_frame(3), required_portrait_frame(4)), (10, 7, 2));
    }

    #[test]
    fn automatic_jobs_stop_at_fifty_even_in_a_larger_reserve() {
        let mut c = Campaign::new(Vec::new(), 1);
        c.band = vec![Member::new(5)];
        for sec in &mut c.production {
            if sec.kind.is_item() {
                sec.spawn_points = 20;
                sec.stock = 50;
            }
        }
        c.assign_production(0, Some(Stones));
        let jobs = c.auto_assign_camp_jobs(400);
        assert_eq!(jobs, [(0, Combat)]);
    }

    #[test]
    fn automatic_batches_do_not_overshoot_or_discard_stock() {
        let gd = game_data!();
        let mut c = Campaign::load(&gd, 1).unwrap();
        c.done.insert("HA".into());
        c.assign_production(0, Some(Arrows));
        c.production[Arrows.index()].spawn_points = 20;
        for (before, after) in [(49, 50), (60, 60)] {
            c.production[Arrows.index()].stock = before;
            c.apply_production("HA");
            assert_eq!(c.production[Arrows.index()].stock, after);
        }
    }

    #[test]
    fn leaving_sherwood_gives_the_members_who_stay_a_job() {
        let mut c = Campaign::new(Vec::new(), 1);
        let m = |p: u32, exp: [i32; 2], health: u8| {
            let mut x = Member::new(p);
            x.exp = exp;
            x.health = health;
            x
        };
        c.band = vec![
            m(0, [100, 100], 100), // 0 Robin: in the team
            m(2, [60, 0], 100),    // 1 Little John: strong fighter
            m(7, [1, 1], 40),      // 2 wounded merry man
            m(7, [1, 1], 100),     // 3
            m(8, [1, 1], 100),     // 4
            m(6, [20, 70], 100),   // 5 Marian: archer
            m(9, [1, 1], 100),     // 6 placed by the player
            m(4, [1, 1], 100),     // 7 Stuteley: leader of apples / nets
        ];
        c.team = vec![0];
        c.production[Arrows.index()].stock = 50; // full reserve
        assert!(c.assign_production(6, Some(Herbs)));
        let jobs = c.auto_assign_camp_jobs(400);
        let job = |b: usize| jobs.iter().find(|j| j.0 == b).map(|j| j.1);
        assert_eq!(job(0), None, "the team leaves");
        assert_eq!(job(6), None, "the player's placement stays");
        assert_eq!(c.member_production_zone(6), Some(Herbs));
        assert_eq!(job(2), Some(Healing));
        assert_eq!(job(1), Some(Combat));
        assert_eq!(job(5), Some(Herbs));
        assert_eq!(job(7), Some(Apples), "a leader goes to his own workplace");
        for b in [3, 4] {
            let k = job(b).expect("everyone else produces");
            assert!(k.is_item() && k != Arrows && k != Herbs, "{b}: {k:?}");
        }
        assert_ne!(job(3), job(4), "spread over the emptiest reserves");
        for &(b, k) in &jobs {
            assert_eq!(c.member_production_zone(b), Some(k));
        }
        let r = c.production_report(0, 0, 0);
        assert!(r.auto_jobs.is_empty(), "the report shows the jobs of the recorded departure only");
        c.auto_assigned = jobs;
        let r = c.production_report(0, 0, 0);
        assert_eq!(r.auto_jobs.first().map(|j| j.0), Some(Healing));
        let line = crate::ui::production_report::auto_jobs_line(&r, |p| pc_display_name(p).to_string()).unwrap();
        assert!(line.contains("Infirmary: 1 Merry Man") && line.contains("Combat training: Little John"), "{line}");
    }

    fn table() -> Option<Vec<CampaignMission>> {
        let gd = test_game_data()?;
        Some(parse_missions(&gd.read(&["DATA", "Configuration", "profile.cpf"]).unwrap()).unwrap())
    }

    /// DB (defence of Leicester, goal 3) with two ambushes, after SD at level 3.
    fn defence_campaign(extra: &[&str]) -> Option<Campaign> {
        let ms = table()?;
        let pick: Vec<CampaignMission> =
            ms.into_iter().filter(|m| ["DB", "TA", "TB"].contains(&m.id.as_str()) || extra.contains(&m.id.as_str())).collect();
        let mut c = Campaign::new(pick, 1);
        c.random_appearance = false;
        c.done.extend(["SD", "HF"].map(String::from));
        c.level = Some(3);
        c.refresh();
        Some(c)
    }

    #[test]
    fn strategic_fields_and_gates_decode() {
        let Some(ms) = table() else { return };
        let by = |id: &str| ms.iter().find(|m| m.id == id).unwrap().clone();
        let db = by("DB");
        assert_eq!(db.strategy, Strategy { goal: 3, reserve: 0, price: 2000, price_step: 1000, men_per_coat: 3 });
        assert_eq!(by("AC").strategy, Strategy { goal: 12, reserve: 7, price: 3500, price_step: 1500, men_per_coat: 3 });
        assert_eq!(db.level_change, [4, 1, 1]);
        assert_eq!(db.level_gate.map(|g| g.iter().position(|&f| f != 0)), Some(Some(3)));
        assert!(by("HB").level_gate.is_none() && by("HB").window == (5000, 200_000));
        // The money window: H02 needs £5000; Emb06 only shows while the purse holds at most £20000.
        let mut c = Campaign::new(ms.clone(), 1);
        c.done.extend(["HA", "SA", "EZ"].map(String::from));
        assert!(!c.eligible(&by("HB")));
        c.money = 5000;
        assert!(c.eligible(&by("HB")) && c.eligible(&by("EF")));
        c.money = 20_001;
        assert!(!c.eligible(&by("EF")));
        // Level gate: DB only at level 3; with no level (0xff) the gate reads +0x54 and passes.
        c.done.insert("SD".into());
        assert!(c.eligible(&db));
        c.level = Some(4);
        assert!(!c.eligible(&db));
        c.level = Some(3);
        assert!(c.eligible(&db));
        // A lost requirement counts too (offer state 2).
        c.done.remove("SD");
        c.defeated.insert("SD".into());
        assert!(c.eligible(&db));
    }

    #[test]
    fn scot_flags_give_the_mission_skills() {
        let gd = game_data!();
        let c = Campaign::load(&gd, 1).unwrap();
        for m in &c.missions {
            assert!(m.required_skills.iter().all(|s| SCOT_FLAG_SKILLS.contains(s)), "{} {:?}", m.id, m.required_skills);
        }
        assert!(has_skill(&[3], 2) && has_skill(&[14], 13) && has_skill(&[26], 25) && !has_skill(&[2], 3));
    }

    #[test]
    fn defence_is_bought_with_coats_of_arms() {
        let Some(mut c) = defence_campaign(&[]) else { return };
        let db = c.index_of("DB").unwrap();
        assert_eq!(c.offer, vec![db]);
        assert_eq!(c.strategic.as_deref(), Some("DB"));
        let tac: Vec<&str> = c.tactical.iter().map(|&i| c.missions[i].id.as_str()).collect();
        assert_eq!(tac, ["TA", "TB"]);
        assert!(!c.choose(db, true));
        assert!(!c.can_buy(db));
        c.money = 10_000;
        assert!(c.buy_coat(db) && c.blazons == 1 && c.money == 8000 && c.coat_price(db) == 3000);
        assert!(c.buy_coat(db) && c.blazons == 2 && c.money == 5000);
        // The third coat fills the goal: the defence is won (+0x60 = 4) and leaves the map.
        assert!(c.buy_coat(db));
        assert_eq!((c.money, c.blazons, c.level), (1000, 0, Some(4)));
        assert!(c.done.contains("DB") && !c.offer.contains(&db));
        assert_eq!(c.defence_result, Some(("DB".into(), true)));
    }

    #[test]
    fn merry_men_become_coats_of_arms() {
        let Some(mut c) = defence_campaign(&[]) else { return };
        let db = c.index_of("DB").unwrap();
        assert!(!c.can_send_men(db));
        c.band.extend((7..13).map(Member::new));
        c.refresh();
        assert!(c.begin_send_men(db) && c.sending_men && c.team.len() == 6);
        let r = c.send_men();
        assert_eq!(r.coats, 2);
        assert_eq!(r.captured.len() + r.killed.len(), 6);
        assert_eq!((c.band.len(), c.lost.len(), c.blazons), (1, r.captured.len(), 2));
        assert!(!c.done.contains("DB"));
        // An ambush won with the last coat settles the defence at mission end.
        let ta = c.index_of("TA").unwrap();
        assert!(c.can_ambush(db) && c.choose(ta, true));
        c.blazons += 1;
        c.complete("TA");
        assert!(c.done.contains("DB") && c.blazons == 0 && c.level == Some(4));
    }

    #[test]
    fn unsettled_defence_is_lost_when_it_expires() {
        let Some(mut c) = defence_campaign(&["ED"]) else { return };
        let db = c.index_of("DB").unwrap();
        assert!(c.offer.contains(&db));
        c.money = 3000;
        assert!(c.buy_coat(db) && c.blazons == 1);
        for _ in 0..4 {
            c.pass_turn();
        }
        assert!(c.defeated.contains("DB") && c.expired.contains("DB"));
        assert_eq!((c.level, c.blazons), (Some(1), 0));
        assert_eq!(c.defence_result, Some(("DB".into(), false)));
        // A lost attack also drops the level and its coats.
        let Some(ms) = table() else { return };
        let mut c = Campaign::new(ms.into_iter().filter(|m| m.id == "AB").collect(), 1);
        c.done.insert("DB".into());
        c.level = Some(4);
        c.refresh();
        assert_eq!(c.strategic.as_deref(), Some("AB"));
        c.blazons = 4;
        assert!(c.fail_file("Str02_Der_MP"));
        assert_eq!((c.level, c.blazons), (Some(3), 0));
        assert!(c.defeated.contains("AB"));
    }

    #[test]
    fn merryman_recruit_keeps_veteran_levels_and_seeds_new_men() {
        // `0x4524b0` writes no experience: a returning man keeps his levels.
        let mut c = Campaign::new(Vec::new(), 3);
        for p in FIRST_MERRY_MAN..PC_PROFILES.len() as u32 {
            c.pc_base_exp.insert(p, [7, 9]);
        }
        let mut vet = Member::new(FIRST_MERRY_MAN + 1);
        vet.exp = [40, 60];
        vet.state = MemberState::Wounded;
        c.lost.push(vet);
        let mut returned = false;
        let mut fresh = false;
        for _ in 0..16 {
            let had_lost = !c.lost.is_empty();
            let b = c.recruit_member(0x10000);
            let m = &c.band[b];
            if had_lost && c.lost.is_empty() {
                assert_eq!((m.exp, m.state, m.health), ([40, 60], MemberState::Ready, 100));
                returned = true;
            } else {
                assert_eq!(m.exp, [7, 9]);
                fresh = true;
            }
        }
        assert!(returned && fresh);
        // #241 still writes the script's explicit levels.
        c.recruit(2, 33, 44);
        assert_eq!(c.band.last().unwrap().exp, [33, 44]);
    }

    #[test]
    fn team_fills_free_scot_slots_and_recruits_join() {
        // Fixed heroes come from the team; free points take the rest; missing members leave points empty.
        let team: Vec<String> = ["Stuteley", "RobinHood", "MerryManA"].iter().map(|s| s.to_string()).collect();
        assert_eq!(
            assign_team(&[0, 4, 0, 0], &team),
            vec![Some("Stuteley".into()), Some("RobinHood".into()), Some("MerryManA".into()), None]
        );
        // A fixed hero outside the team is placed anyway (the scripts need him).
        assert_eq!(assign_team(&[2, 0], &team), vec![Some("LadyMarian".into()), Some("Stuteley".into())]);
        let mut c = Campaign::new(Vec::new(), 3);
        c.recruit(3, 50, 0);
        assert_eq!((c.band[1].rhs(), c.band[1].exp), ("MerryManC", [50, 0]));
        // A dead merry man is removed permanently (`0x493c8b` → `0x455b20`), never moved to `lost` (`0x51460b` only).
        c.team = vec![0, 1];
        c.absorb(&HqLink::default(), &HashMap::new(), 0, &[("MerryManC (x)".into(), true), ("RobinHood".into(), false)]);
        assert_eq!(c.band.len(), 1);
        assert!(c.lost.is_empty());
        // A member captured during `send_men` (`0x51460b`) can return via recruit (+0x1c0).
        c.lost.push(c.new_member(9));
        for _ in 0..8 {
            c.recruit(1, 0, 0);
        }
        assert!(c.flag_1c0 && c.lost.is_empty());
    }

    #[test]
    fn team_cap_follows_mission_deployment_count() {
        let mut c = Campaign::load(&game_data!(), 1).unwrap();
        for _ in 0..5 {
            c.band.push(c.new_member(7));
        }
        // Deployment cap comes from chosen+0x72 (`#174` `0x579300`), loaded from `.rhm` SCOT starts (`0x56bd00`).
        let sa = c.index_of("SA").expect("SA (S01) in profile");
        let sb = c.index_of("SB").expect("SB (S02) in profile");
        assert_eq!(c.missions[sa].deployment_count, 1);
        assert_eq!(c.missions[sb].deployment_count, 4);
        assert_eq!(c.default_team(sb).len(), 4);
        c.chosen = Some("SB".into());
        assert_eq!(c.team_cap(), 4);
        c.team = vec![0, 1, 2, 3];
        assert!(!c.toggle_member(4), "refused once chosen+0x72 places are filled");
        assert_eq!(c.team.len(), 4);
    }

    #[test]
    fn reoffered_defence_resets_its_state() {
        let Some(mut c) = defence_campaign(&[]) else { return };
        let db = c.index_of("DB").unwrap();
        c.money = 10_000;
        assert!(c.buy_coat(db) && c.buy_coat(db) && c.buy_coat(db));
        assert!(c.done.contains("DB"));
        assert_eq!(c.level, Some(4));
        assert_eq!(c.coat_price(db), 5000);
        // Dropping back to level 3 re-triggers DB with its state reset to unresolved and its price kept.
        c.level = Some(3);
        c.refresh();
        assert!(c.offer.contains(&db));
        assert!(!c.done.contains("DB") && !c.defeated.contains("DB"));
        assert_eq!(c.coat_price(db), 5000);
    }

    #[test]
    fn negative_money_is_clamped_and_keeps_missions_offered() {
        let Some(ms) = table() else { return };
        let mut c = Campaign::new(ms, 1);
        c.random_appearance = false;
        assert_eq!(c.money, 0);
        c.absorb(&HqLink::default(), &HashMap::new(), -50, &[]);
        assert_eq!(c.money, 0);
        c.complete("HA");
        c.absorb(&HqLink::default(), &HashMap::new(), -500, &[]);
        assert_eq!(c.money, 0);
        c.refresh();
        assert!(!c.offer.is_empty(), "campaign map must still offer missions at 0 gold");
        assert!(c.offer.iter().any(|&i| c.missions[i].id == "SA"));
    }

    #[test]
    fn send_men_deduplicates_duplicate_team_indices() {
        let Some(mut c) = defence_campaign(&[]) else { return };
        let db = c.index_of("DB").unwrap();
        // Add 4 merry men (indices 1..=4); DB needs 3 men per coat.
        c.band.extend((7..11).map(Member::new));
        c.refresh();
        assert!(c.begin_send_men(db));
        c.team = vec![1, 1, 2, 2, 3, 4, 4, 99];
        let r = c.send_men();
        assert_eq!(r.coats, 1);
        assert_eq!(r.captured.len() + r.killed.len(), 3);
        assert_eq!(c.band.len(), 2); // Robin + 1 remaining merry man

        c.team = vec![1, 1, 1];
        let r2 = c.send_men();
        assert_eq!(r2.coats, 0);
        assert!(r2.captured.is_empty() && r2.killed.is_empty());
        assert_eq!(c.band.len(), 2);
    }

    #[test]
    fn sherwood_production_formulas_and_inventory_restock() {
        let gd = game_data!();
        let mut c = Campaign::load(&gd, 1).unwrap();
        // Verify mission effort (+0x52) decoded from profile.cpf.
        assert_eq!(c.by_id("HA").unwrap().effort, 600);
        assert_eq!(c.by_id("TA").unwrap().effort, 200);
        assert_eq!(c.by_id("HQ").unwrap().effort, 0);

        // Band: 0 Robin, 1 LittleJohn (2), 2 FriarTuck (3), 3 MerryManA (7, bow), 4 MerryManB (8, no bow).
        c.band.push(Member::new(2));
        c.band.push(Member::new(3));
        c.band.push(Member::new(7));
        c.band.push(Member::new(8));

        // Archery needs bow slot 1 (`0x580940`).
        assert!(!c.assign_production(4, Some(Archery)));
        assert!(!c.assign_production(1, Some(Trophies)));
        assert!(c.assign_production(0, Some(Arrows)));
        assert!(c.assign_production(3, Some(Arrows)));
        // 600 effort, rate 5, leader 1.5: 9 arrows.
        c.done.insert("HA".into());
        assert!(c.apply_production("HA"));
        let arrows = &c.production[Arrows.index()];
        assert_eq!((arrows.last_produced, arrows.stock, arrows.reserve_full), (9, 9, false));

        // 600 effort, rate 170, leader 2.0: 2040 XP.
        assert!(c.assign_production(0, Some(Archery)));
        assert!(c.assign_production(3, Some(Archery)));
        // 600 effort, rate 340, leader 2.0: 4080 XP.
        assert!(c.assign_production(1, Some(Combat)));
        assert!(c.assign_production(4, Some(Combat)));
        assert!(c.apply_production("HA"));
        assert_eq!((c.band[3].exp[1], c.band[3].exp_progress[1]), (20, 40));
        assert_eq!((c.band[4].exp[0], c.band[4].exp_progress[0]), (40, 80));

        // Healing (sector 11, rate 20): tactical effort 200 with Friar Tuck (1.5x) -> trunc(200 * 1.5 * 0.2) = +60 HP.
        c.band[4].health = 30;
        c.band[4].state = MemberState::Wounded;
        assert!(c.assign_production(2, Some(Healing)));
        assert!(c.assign_production(4, Some(Healing)));
        c.done.insert("TA".into());
        assert!(c.apply_production("TA"));
        assert_eq!(c.band[4].health, 90);
        // Second tactical heals +60 -> capped at 100 and Ready!
        assert!(c.apply_production("TA"));
        assert_eq!((c.band[4].health, c.band[4].state), (100, MemberState::Ready));

        assert!(!c.apply_production("HB"));

        // Difficulty ammo caps (`0x49d5e0`).
        assert_eq!((max_slot_ammo(12, 0), max_slot_ammo(12, 1), max_slot_ammo(12, 2)), (15, 12, 9));
        assert_eq!((max_slot_ammo(6, 0), max_slot_ammo(6, 1), max_slot_ammo(6, 2)), (8, 6, 4));

        c.difficulty = 1;
        c.band[0].ammo = Some([5, 0, 6]); // Robin spent 7 arrows (cap 12)
        c.team = vec![0];
        let drawn = c.restock_team_from_production();
        assert_eq!(drawn, 7);
        assert_eq!(c.band[0].ammo, Some([12, 0, 6]));
        assert_eq!(c.production[Arrows.index()].stock, 2);

        // Reserve cap and reserve_full flag (`0x580cfd`).
        c.production[Nets.index()].stock = 14;
        assert!(c.assign_production(3, Some(Nets)));
        assert!(c.apply_production("HA")); // +3 nets -> raw 17 >= 15 cap
        let nets = &c.production[Nets.index()];
        assert_eq!((nets.last_produced, nets.stock, nets.reserve_full), (3, 15, true));

        // Report matches `0x5a1c30`: leader excluded from training/healing count (`0x5a1fda`).
        let rep = c.production_report(1200, 90, 600);
        assert!(rep.items.iter().any(|i| i.kind == Nets && i.reserve_full));
        assert!(rep.activities.iter().any(|a| a.kind == Healing && a.men == 1 && a.leader == Some(3)));
    }

    #[test]
    fn r36_absorb_removes_the_deployed_dead_member_not_the_first_of_its_profile() {
        let mut c = Campaign::new(Vec::new(), 3);
        let mut home = Member::new(9);
        home.exp = [11, 11];
        let mut deployed = Member::new(9);
        deployed.exp = [22, 22];
        c.band.push(home); // 1
        c.band.push(deployed); // 2
        c.team = vec![0, 2];
        c.absorb(&HqLink::default(), &HashMap::new(), 0, &[("RobinHood (start)".into(), false), ("MerryManC (start)".into(), true)]);
        assert!(c.lost.is_empty(), "mission death removes permanently (`0x493c8b` → `0x455b20`), never adds to lost");
        assert_eq!(c.band.len(), 2);
        assert!(c.band.iter().any(|m| m.profile == 9 && m.exp == [11, 11]), "the one at home stays");
        // Two deployed of one profile: each pairs with its own member in team order.
        let mut c = Campaign::new(Vec::new(), 3);
        let mut m1 = Member::new(9);
        m1.exp = [11, 11];
        let mut m2 = Member::new(9);
        m2.exp = [22, 22];
        c.band.push(m1); // 1
        c.band.push(m2); // 2
        c.team = vec![2, 1];
        c.absorb(&HqLink::default(), &HashMap::new(), 0, &[("MerryManC (a)".into(), true), ("MerryManC (b)".into(), false)]);
        assert_eq!(c.band.len(), 2);
        assert_eq!(c.band[1].exp, [11, 11], "first deployed = team[0] (band[2]) removed; team[1] (band[1]) kept");
    }

    /// `AddPCToGang` on a TOTO merry man adds a fresh member; a named hero joins once (`0x4a1010`).
    #[test]
    fn r36_gang_join_adds_a_fresh_merry_man() {
        let mut c = Campaign::new(Vec::new(), 3);
        let mut vet = Member::new(9);
        vet.exp = [40, 60];
        c.band.push(vet);
        let link = HqLink { gang_added: vec![9, 0], ..Default::default() };
        let created = c.absorb(&link, &HashMap::new(), 0, &[]);
        assert_eq!(created, vec![(9, 2)]);
        assert_eq!(c.band.len(), 3);
        assert_eq!(c.band[1].exp, [40, 60]);
        let mut hero = crate::actions::Hero::default();
        (hero.health, hero.ammo, hero.name) = (27, [1, 2, 3], Some([4, 5]));
        c.absorb_joined_pc(2, &hero, None);
        assert_eq!((c.band[2].health, c.band[2].state), (27, MemberState::Wounded));
        assert_eq!((c.band[2].ammo, c.band[2].name), (Some([1, 2, 3]), Some([4, 5])));
    }

    /// `0x453e60`: a start point takes a man with its skills, wherever he stands in the team.
    #[test]
    fn a_start_point_gets_a_man_with_its_skills() {
        let gd = game_data!();
        let mut c = Campaign::load(&gd, 1).unwrap();
        // H02 wants a carrier on its second point and a climber on its third.
        c.band = [0, 7, 9, 5, 3].into_iter().map(|p| c.new_member(p)).collect();
        c.team = vec![0, 1, 2, 3];
        let m = c.by_file("H02_Not_EC").unwrap().clone();
        let team = c.placed_team(&m);
        let placed = assign_team(&m.starts.iter().map(|p| p.fixed).collect::<Vec<_>>(), &team);
        for (who, p) in placed.iter().zip(&m.starts) {
            let skills = who.as_deref().and_then(pc_index).map(|p| c.profile_skills(p).to_vec());
            assert!(p.skills.iter().all(|&s| skills.as_ref().is_some_and(|k| has_skill(k, s))), "{placed:?} {:?}", m.starts);
        }
        let mut all: Vec<_> = placed.into_iter().flatten().collect();
        all.sort_unstable();
        assert_eq!(all, ["LittleJohn", "MerryManA", "MerryManC", "RobinHood", "WillScarlet"][1..]);
    }

    /// `0x454291`: everybody keeps his place in Sherwood until he goes on a mission.
    #[test]
    fn the_band_keeps_its_places_in_sherwood() {
        let gd = game_data!();
        let mut c = Campaign::load(&gd, 1).unwrap();
        c.band.extend([4, 7, 7].map(Member::new));
        c.place_band();
        let spots: Vec<_> = c.band.iter().map(|m| m.camp_spot.unwrap()).collect();
        assert_eq!(spots.iter().collect::<HashSet<_>>().len(), 4);
        for (m, &s) in c.band.iter().zip(&spots) {
            assert_eq!(c.placed_band()[usize::from(s)], m.rhs());
        }
        c.band[1].camp_spot = None;
        c.place_band();
        let again: Vec<_> = c.band.iter().map(|m| m.camp_spot.unwrap()).collect();
        assert_eq!((again[0], again[2], again[3]), (spots[0], spots[2], spots[3]));
    }

    /// `0x55bf00`: the merry men get names of their own, the heroes none; old saves are filled in.
    #[test]
    fn every_merry_man_has_his_own_name() {
        let mut c = Campaign::new(Vec::new(), 3);
        for _ in 0..30 {
            c.recruit_member(0x10000);
        }
        let check = |c: &Campaign| {
            let names = c.names();
            let distinct: HashSet<_> = names.iter().collect();
            assert_eq!((names.len(), distinct.len()), (30, 30));
            assert!(c.band[0].name.is_none() && names.iter().flatten().all(|&n| n < 22));
        };
        check(&c);
        c.band.iter_mut().for_each(|m| m.name = None);
        c.name_members();
        check(&c);
    }
}
