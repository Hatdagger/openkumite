//! Tekken 4 as the main game (the Tekken 4 work's PLAN.md phases 3-5): two of its fighters on one of its arenas, each
//! played by its own move list and the two-fighter rules of [`kumite_sim::t4`] (push-out, hit test, damage, reactions,
//! pushback), drawn from the pack's `t4/fighters/NN.glb` (a clip per motion word), in rounds: 165 health, 60 seconds,
//! two rounds to win (t4conv's fight_ui: `max_hp`, `timer_frames`, `rounds_to_win`; control 151 frames after the
//! round starts, its `timeline`).
//!
//! The round's flow as the PS2's (t4conv's fight_ui, 0x1BC888; the pack's `t4/ui/hud.json`): each fighter's intro
//! before the first round, the round's banners and announcer by its `timeline`, the K.O. table's line and banner, the
//! K.O.'s replay, the winner's pose with "<NAME> WINS", the match's win and loss poses; each move's sounds and voice
//! lines (commands 0xB9-0xBC: a hit's sound is the reaction move's own).
//!
//! shortcut: a round result's camera (its round moves have none) is ours, the replay the last [`REPLAY_FRAMES`] at
//! half speed. Upgrade with Tekken 4's result camera and replay length (PLAN.md phase 9).
//!
//! The CPU is Tekken 4's own ([`kumite_sim::t4::cpu`], set by [`T4Fight::set_cpu`]): it plays its sides from inside
//! the rules' frame like a pad.

use crate::tekken;
pub(super) mod cloth;
pub mod debris;
pub(super) mod ee;
pub(super) mod face;
pub mod fx;
pub(super) mod rig;
pub(super) mod swing;
pub mod wind;

/// Crossover replay state includes costume attachments anchored in world space.
#[derive(Clone)]
pub(crate) struct CrossoverSnapshot {
    fighter: kumite_sim::t4::Fighter,
    swing: Swing,
    cloth: Option<Cloth>,
    swung: u32,
    floor: f32,
}

use crate::tekken::sound::Sound;
use crate::tekken::t4::cloth::Cloth;
use crate::tekken::t4::swing::{Physics, Swing};
use anyhow::{Context, Result};
use glam::{Mat4, Quat, Vec3};
use kumite_assets::Character;
use kumite_sim::input::Pad;
use kumite_sim::t4::cpu::{Cpu, Level};
use kumite_sim::t4::{pad_bits, Fight, MoveList};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Where the two start: their hips this far apart (mm) on x about the arena's start (PCSX2, VS Steve vs Paul on
/// Airport: hips +0xE00 2117 mm apart on the round's first frame, the roots 2037 mm).
const START: f32 = 2117.0;
/// The round clock (60 s).
const ROUND_FRAMES: u32 = 3600;
/// The frames of the fight the K.O.'s replay shows (at half speed).
const REPLAY_FRAMES: usize = 260;
/// A banner's frames in and out (`anim`).
const FADE: u32 = 8;
/// The announcer's voice: each line cuts the last.
const ANNOUNCER: u8 = 40;
/// Rounds to win the match.
pub const ROUNDS_TO_WIN: u32 = 2;
/// The legs' joints (file bones: thigh, shin, foot) and the pelvis, for the feet on the ground (outside TEKKEN FORCE).
const LEGS: [[&str; 3]; 2] = [["bone_017", "bone_018", "bone_019"], ["bone_013", "bone_014", "bone_015"]];
const PELVIS: &str = "bone_012";

/// TRAINING's drill (0x2B6EE0, run by 0x1D4318): its row list's start and the row to do now in the move list's
/// `training.seq` (+4), the frames since it began (+0xC: its clock from 150 on, at most 0x57F39) and, once its last row
/// is done, the time it took (+8).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drill {
    pub start: usize,
    pub at: usize,
    pub frames: u32,
    pub time: Option<u32>,
}

/// TRAINING's lead-in before its clock and its rows count (0x96 frames).
pub const DRILL_LEAD: u32 = 150;

/// Where a round is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Before the first round: a side's intro alone at the arena's middle; frames since.
    Intro(usize, u32),
    /// Frames since the round started (no control till `timeline.control`).
    Start(u32),
    Fight,
    /// The round is over (the winner, None a draw; the K.O. table's line); frames since.
    Over(Option<usize>, usize, u32),
    /// The K.O.'s replay (the winner); frames since.
    Replay(Option<usize>, u32),
    /// The winner's pose and "<NAME> WINS" (DRAW); frames since.
    Result(Option<usize>, u32),
    /// The match is won.
    Won(usize),
}

/// A banner on the screen (text object 0x1EFD20 / 0x1EFFA8): its text (lines), glyph palette, glyph type (2 small,
/// 3 big), its left x (None: centred) and top y on the 640 x 448 screen, starting scale, hold and frames so far.
#[derive(Clone, Debug, PartialEq)]
pub struct Banner {
    pub text: String,
    pub palette: usize,
    pub kind: u32,
    pub x: Option<f32>,
    pub y: f32,
    pub s0: f32,
    pub hold: u32,
    pub age: u32,
}

impl Banner {
    /// Its scale and opacity now: [`FADE`] frames in (from `s0` to 1, from clear), the hold, [`FADE`] frames out.
    pub fn look(&self) -> (f32, f32) {
        let k = self.age as f32 / FADE as f32;
        if self.age < FADE {
            (self.s0 + (1.0 - self.s0) * k, k)
        } else if self.age < FADE + self.hold {
            (1.0, 1.0)
        } else {
            (1.0, (1.0 - (self.age - FADE - self.hold) as f32 / FADE as f32).max(0.0))
        }
    }
}

/// A fighter's round data (the pack's `t4/fighters/NN.json`): each move's sounds by its frame (`[frame, "file", path,
/// volume]` or `[frame, "line", bank, index, "self" | "opp"]`), its voice lines by bank, its round moves' outcomes.
#[derive(Default, Deserialize)]
struct RoundData {
    #[serde(default)]
    sounds: HashMap<String, Vec<Value>>,
    #[serde(default)]
    lines: HashMap<String, Vec<Option<(String, f32)>>>,
    #[serde(default)]
    random_lines: Option<VoiceChoices>,
    #[serde(default)]
    rounds: Value,
    /// Its intro / win-pose cameras (`cameras`: per camera its `keys`, a frame each: eye x y z, target x y z (m, the
    /// fighter's own: +x its forward), roll, vertical fov (degrees)).
    #[serde(default)]
    cameras: Value,
    /// Its model's attachment physics, and each costume's (none: the first's).
    #[serde(default)]
    physics: Physics,
    #[serde(default)]
    costumes: Vec<CostumePhysics>,
}

impl RoundData {
    fn load(root: &Path, id: usize) -> Self {
        kumite_sim::data::load(&root.join(format!("t4/fighters/{id:02}.json"))).map_err(|e| log::warn!("Tekken 4 fighter {id}'s rounds: {e:#}")).unwrap_or_default()
    }

    fn attachments(&self, id: usize, costume: usize) -> (Swing, Option<Cloth>) {
        let p = self.costumes.get(costume).and_then(|c| c.physics.as_ref()).unwrap_or(&self.physics);
        let cloth = p.cloth.as_ref().and_then(|c| {
            let shapes: Vec<_> = p.shapes.iter().map(|s| (s.kind, s.id)).collect();
            Cloth::new(c, &shapes).or_else(|| (log::warn!("Tekken 4 fighter {id}'s cloth names particles it lacks"), None).1)
        });
        (Swing::new(p), cloth)
    }
}

#[derive(Default, Deserialize)]
struct VoiceChoices {
    cooldown: u32,
    attack: Vec<u16>,
    hurt_light: Vec<u16>,
    hurt_heavy: Vec<u16>,
}

#[derive(Default, Deserialize)]
struct CostumePhysics {
    #[serde(default)]
    physics: Option<Physics>,
    /// Its model's slot (0x30F080's: its own effect's).
    #[serde(default)]
    slot: usize,
}

/// The costume (index into the fighter's `costumes`) the select screen gives fighter `c` (the pack's number: its
/// select index) for `button` (1-4: LP, RP, LK, RK), and against `other`, the other side's pick of the same fighter
/// (0x1E4038): the button's costume by how many it has (table 0x30FED0: two 1 1 2 2, three 1 3 2 2, four 1 3 2 4),
/// Violet's four turned by two; one not offered gives the next (0x1E5128); the other side's gives another (Xiaoyu,
/// Christie: 3 -> 1, else 1 <-> 2; Violet 1 <-> 2, 3 <-> 4; the rest the next of two).
/// shortcut: every costume counts as unlocked (0x1EC6E0's save test: a cleared save's); upgrade with Tekken 4's
/// save.
pub fn costume(list: &MoveList, c: usize, button: u8, other: Option<usize>) -> usize {
    let n = list.costumes.len();
    let offered = |k: usize| list.costumes.get(k).is_some_and(|o| o.file.is_some());
    let table: [usize; 4] = match list.costumes.iter().filter(|o| o.file.is_some()).count() {
        ..3 => [0, 0, 1, 1],
        3 => [0, 2, 1, 1],
        _ => [0, 2, 1, 3],
    };
    let mut k = table[usize::from(button.clamp(1, 4) - 1)];
    if c == 15 && n == 4 {
        k ^= 2;
    }
    // (0x1E5128: the next one offered)
    let next = |k: usize| (1..=n).map(|d| (k + d) % n.max(1)).find(|&j| offered(j)).unwrap_or(0);
    if !offered(k) {
        k = next(k);
    }
    if other == Some(k) {
        k = match c {
            7 | 8 if k == 2 => 0,
            7 | 8 | 15 => k ^ 1,
            _ => (k + 1) & 1,
        };
    }
    k
}

pub mod brawl;
mod cross_scale;
mod extra;
pub use extra::{Extra, TTT, TTT_SCALE};
pub mod force;

#[derive(Clone)]
pub struct T4Fight {
    pub characters: [Arc<Character>; 2],
    pub lists: [Arc<MoveList>; 2],
    /// Each side's opponent's list as it plays it after a hit or throw ([`MoveList::lent`]); `cross`: the two lists
    /// differ (a mirror match's are the same).
    lent: [Arc<MoveList>; 2],
    cross: bool,
    pub fight: Fight,
    /// Each side's clip of each motion word.
    clips: Arc<[HashMap<u32, usize>; 2]>,
    /// Each side's node of each file bone, and each node's parent (the helper bones' solver, [`crate::tekken::t4::rig`]).
    bones: [Vec<usize>; 2],
    parents: [Vec<Option<usize>>; 2],
    /// The fight's floor (game units), if the arena has one, and the arena's ground (m) the feet stand on.
    pub floor: Option<Arc<kumite_sim::Floor>>,
    /// The arena's place (kumite_assets::Stage::t4_place): the PS2's arena metres to the fight's.
    pub place: Mat4,
    crossover_floor: f32,
    crossover_scale: f32,
    pub ground: Arc<Vec<Vec3>>,
    ground_index: tekken::feet::GroundIndex,
    soles: [tekken::feet::Soles; 2],
    /// The fight area's middle (mm, x / z) and P1's facing there, its spots ([`T4Fight::set_area`]).
    centre: [f32; 2],
    facing: u16,
    spots: Option<[f32; 4]>,
    pub phase: Phase,
    /// The round (1, 2, ...), the rounds each side won, the clock's frames left.
    pub round: u32,
    pub wins: [u32; 2],
    pub clock: u32,
    /// The rounds to win ([`ROUNDS_TO_WIN`]; SURVIVAL's one), full health +0x6C0 by the mode (0x1972D8) and each side's
    /// health at the fight's start (+0x6C4 carried over, 0x1989D8).
    pub rounds_to_win: u32,
    /// Each round's clock (GAME OPTIONS' ROUND TIME; u32::MAX its infinity).
    pub round_frames: u32,
    pub max_health: i32,
    pub start_health: [i32; 2],
    /// Each side's health as the last round ended (its K.O. or time up), before the result puts both back.
    pub ended: [i32; 2],
    /// The fight camera's rise (0x2188E4, 0..60).
    rise: u8,
    /// The pack's root, the fight UI (`t4/ui/hud.json`'s `banners`), the global SE by id (`t4/sound/se.json`: path,
    /// volume) and each side's round data.
    root: PathBuf,
    ui: Arc<Value>,
    se: Arc<HashMap<u16, (String, f32)>>,
    data: [Arc<RoundData>; 2],
    /// This step's sounds, the banners up.
    pub sounds: Vec<Sound>,
    pub banners: Vec<Banner>,
    /// Each side's move and frame whose sounds have played.
    heard: [(u32, u32); 2],
    voice_wait: [u32; 2],
    /// The fight's last frames (the replay's) and the replay's camera.
    history: VecDeque<Arc<Fight>>,
    replay_cam: kumite_sim::t4::ReplayCamera,
    /// The round result's camera ([`kumite_sim::t4::ResultCamera`]), the fight area (0x1A7430) and SURVIVAL's run
    /// (its win picks scene state 8, 0x1E05A8).
    result_cam: Option<kumite_sim::t4::ResultCamera>,
    /// The round start's shot to come (gp-0x5E60, [`kumite_sim::t4::ResultCamera::ready`]).
    ko_shot: i32,
    pub area: usize,
    pub survival: bool,
    /// The outcomes' picks (deterministic).
    seed: u32,
    /// A round move's camera (command 0x80B3 0x4000 | k from its first frame, 0x21B328 mode 8): the side, its camera,
    /// where it stands (the fighter's root on the floor, m, and its facing then) and the frames since.
    shot: Option<(usize, usize, Vec3, u16, u32)>,
    /// PRACTICE: P2 the dummy (0x19F704), no rounds nor clock, health back once a side stands in its stance again.
    pub practice: bool,
    /// TRAINING's drill under way (practice's dummy; health full each frame).
    pub drill: Option<Drill>,
    /// Each side's costume (its slot & 3, 0x1E3310).
    costume: [u8; 2],
    /// PRACTICE's DAMAGE line (0x1ACBA0, 0x2AFC78 +0x308 / +0x314): the dummy's damage of the last frame it took any
    /// and that as a percent of the undiluted (truncated).
    /// shortcut: +0x310's percent is left out; upgrade with its callers
    pub damage: (u32, u32),
    /// PRACTICE's attack levels at the hits and guards ([`Mark`]), and the frames of its COUNTER, CLEAN and WALL HIT
    /// lines (0x2AFC78 +0x300 / +0x304 / +0x630: 120, one less a frame): COUNTER when the dummy takes damage on its
    /// strong side (+0x25A), CLEAN by a clean hit's record (+0x32E) of a move without +0x28 bit 21 (0x1AD148), WALL HIT
    /// at a move's effect 0xA8 (0x1AC720, 0x1ADE3C).
    pub marks: Vec<Mark>,
    pub lines: [u32; 3],
    /// PRACTICE's combo line ([`kumite_sim::t4::Combo`]: N HITS, N DAMAGE) and P1's move names (0x2AF2F8 + 0x34C: 8
    /// slots of frames left and COMMAND LIST row, 0x1AAC20; one less a frame as drawn, 0x1AAD98).
    /// shortcut: the dummy's names (shown with its settings 2 / 10) are left out; upgrade with the dummy's settings.
    pub combo: kumite_sim::t4::Combo,
    pub said: [(u32, usize); 8],
    /// ARCADE's CONTINUE? over the won match: the loser alone, held down in its lose move, the camera before it (PCSX2).
    pub show_loser: bool,
    /// The 3D picture's width over its height as shown (the app's; TAG BRAWL's camera frames the four across it).
    pub aspect: f32,
    /// A player against the CPU (STORY BATTLE, ARCADE, TIME ATTACK): the CPU's round reads YOU LOSE (PCSX2 t4eng11).
    pub solo: bool,
    /// The arena's wall quads (fight space, mm: [`kumite_sim::t4::Wall`]), each new fight's.
    walls: Arc<[kumite_sim::t4::Wall]>,
    /// Each side's swinging attachments ([`Swing`]) and the frame count they last ran at.
    swing: [Swing; 2],
    /// Each side's cloth ([`Cloth`]: its costume's, if it has one).
    cloth: [Option<Cloth>; 2],
    swung: u32,
    /// The sides the CPU plays and where the game stands (its parameters at each round's start, 0x1C3800), and its data
    /// (the pack's `t4/cpu.json`).
    cpu: Option<([bool; 2], Level)>,
    cpu_data: Arc<kumite_sim::t4::cpu::Data>,
    /// The event cameras' table (`t4/camera.json`).
    camera_events: Arc<kumite_sim::t4::CameraEvents>,
    /// The particle effects ([`crate::tekken::t4::fx`]) and the frame count whose effects they took.
    pub effects: tekken::t4::fx::Effects,
    /// The breakable objects' flying debris ([`crate::tekken::t4::debris`], the pack's `t4_breaks`).
    pub debris: tekken::t4::debris::Debris,
    sparked: u32,
    /// The arena's number (the pack's, as the PS2's 0x35A45C): its dust's kinds.
    pub stage: usize,
    /// The arena's wind ([`crate::tekken::t4::wind`], [`T4Fight::set_stage`]).
    wind: tekken::t4::wind::Wind,
    /// TAG BRAWL (OpenKumite's own mode, [`brawl`]): the other two and the four's rules; this fight shows the first
    /// members.
    pub brawl: Option<Box<brawl::Brawl>>,
    /// TEKKEN FORCE ([`force`]): its script, soldiers and their bodies; this fight shows the player and the boss.
    pub force: Option<Box<force::Force>>,
    /// The sides not drawn (TEKKEN FORCE's bodies waiting off the stage).
    pub hidden: [bool; 2],
    /// The sides Tekken Tag Tournament's fighters play (EXTRA FIGHTERS, [`extra`]).
    pub extra: [Option<Box<extra::Extra>>; 2],
    /// A throw between a Tekken Tag Tournament fighter and another ([`extra::Paired`]).
    paired: extra::Paired,
}

/// The floor under the fight camera's eye `p` over the lower one under `f`'s fighters (the camera's frame: its view is
/// put back over that, [`T4Fight::camera`]; the PS2's are both the arena's), `was` kept where there is none.
fn eye_floor<'a>(floor: Option<&'a kumite_sim::Floor>, f: &Fight) -> impl Fn([f32; 3], f32) -> f32 + 'a {
    let g = f.p.iter().map(|p| floor.map_or(0.0, |fl| p.floor_at(fl, Vec3::new(p.hips[0], 0.0, p.hips[2])))).fold(f32::INFINITY, f32::min);
    move |p, was| floor.map_or(was, |fl| fl.eye(Vec3::new(p[0], 0.0, p[2]), was + g) - g)
}

/// A PCSX2 practice state's places (`--start`, the fight's frame): P1's root, facing (65536 a turn) and its stance's
/// frame, P2's hips, and the fight camera (place, look-at, yaw, pitch: [`Fight::set_camera`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    pub root: [f32; 2],
    pub facing: u16,
    pub frame: u32,
    pub hips: [f32; 2],
    pub camera: Option<([f32; 3], [f32; 3], u16, i32)>,
    /// P2's stance frame (0: its first).
    pub frame2: u32,
    /// The fight camera's rise (+0x38) as the state had it.
    pub rise: f32,
}

/// A level shown at a hit in PRACTICE (0x24ED58: a copy of the practice HUD's group 240 + 10 `kind`, its ring, burst
/// and label animated by 0x24E970 for 60 frames).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    /// HIGH, MIDDLE, MIDDLE (green), LOW, !
    pub kind: usize,
    /// The hit point (mm).
    pub at: Vec3,
    pub guarded: bool,
    pub age: u32,
}

impl Mark {
    pub const LIFE: u32 = 60;

    /// 0x1AC2C0: the attacker's hit level +0x154 to the group.
    fn kind(level: u16) -> usize {
        match level {
            0x412 => 0,
            0x31F => 2,
            0x10F => 3,
            0x607 | 0x706 => 4,
            _ => 1,
        }
    }

    /// The ring's, burst's and label's scale, alpha and turn (radians) at the mark's age: 0x24E970 moves each from 1 /
    /// 1 / 0 to its targets of frames 2, 40 and 60 (gp-0x7080..-0x704C) a step a frame.
    pub fn look(&self) -> [(f32, f32, f32); 3] {
        const KEYS: [u32; 4] = [0, 2, 40, 60];
        const TO: [[(f32, f32, f32); 4]; 3] = [
            [(1.0, 1.0, 0.0), (1.2, 0.6, 0.0), (1.2, 0.6, -1.570_796_4), (1.4, 0.0, -2.094_395_2)],
            [(1.0, 1.0, 0.0), (2.4, 0.6, 0.0), (2.6, 0.4, 1.570_796_4), (2.6, 0.0, 2.094_395_2)],
            [(1.0, 1.0, 0.0), (1.0, 1.0, 0.0), (1.0, 1.0, 0.0), (1.0, 0.5, 0.0)],
        ];
        let a = self.age.min(Self::LIFE);
        let k = KEYS.windows(2).position(|w| a <= w[1]).unwrap_or(2);
        let t = (a - KEYS[k]) as f32 / (KEYS[k + 1] - KEYS[k]) as f32;
        let lerp = |x: f32, y: f32| x + (y - x) * t;
        TO.map(|v| (lerp(v[k].0, v[k + 1].0), lerp(v[k].1, v[k + 1].1), lerp(v[k].2, v[k + 1].2)))
    }
}

impl T4Fight {
    /// Gameplay checksum for rollback and replay verification. Use explicit
    /// 32-bit words on both native and wasm. Never hash renderer or audio state.
    pub fn net_hash(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325_u64;
        let mut add = |x: u32| h = (h ^ u64::from(x)).wrapping_mul(0x0100_0000_01b3);
        let side = |w: Option<usize>| w.map_or(if self.brawl.is_some() { 4 } else { 2 }, |k| k as u32);
        let phase = match self.phase {
            Phase::Intro(k, t) => [0, k as u32, t, 0],
            Phase::Start(t) => [1, 0, t, 0],
            Phase::Fight => [2, 0, 0, 0],
            Phase::Over(w, k, t) => [3, side(w), t, k as u32],
            Phase::Replay(w, t) => [4, side(w), t, 0],
            Phase::Result(w, t) => [5, side(w), t, 0],
            Phase::Won(w) => [6, w as u32, 0, 0],
        };
        phase.into_iter().chain(self.wins).chain([self.round, self.clock, self.seed, self.ended[0] as u32, self.ended[1] as u32]).for_each(&mut add);
        let (sim, actors) = if let Some(b) = self.brawl.as_deref() {
            let m = &b.melee;
            add(0x42524157);
            add(u32::from(b.intro_mates));
            if let Phase::Intro(k, _) = self.phase {
                let p = if b.intro_mates { &b.mates.fight.p[k] } else { &self.fight.p[k] };
                add(p.mv);
                add(p.frame);
            }
            b.finisher.unwrap_or([4; 2]).map(|a| a as u32).into_iter().for_each(&mut add);
            add(b.wins.len() as u32);
            b.wins.iter().copied().for_each(&mut add);
            for a in 0..m.actors.len() {
                add(b.teams[a] as u32);
                add(m.target[a] as u32);
                add(u32::from(m.cpu[a].is_some()));
            }
            m.down.iter().copied().map(u32::from).for_each(&mut add);
            m.taken.iter().for_each(|&d| add(d as u32));
            for &(a, b) in &m.links {
                add(a as u32);
                add(b as u32);
            }
            (&m.fight, &m.actors[..])
        } else if let Some(f) = self.force.as_deref() {
            [f.frames, f.timer, f.score, f.kills, f.chain, f.chain_left, u32::from(f.boss), f.over.map_or(2, u32::from)].into_iter().chain(f.taken).for_each(&mut add);
            for &flag in &f.flags {
                add(u32::from(flag));
            }
            for i in f.players.iter().chain(&f.melee.target) {
                add(*i as u32);
            }
            for &(a, b) in &f.melee.links {
                add(a as u32);
                add(b as u32);
            }
            for e in &f.enemies {
                add(u32::from(e.is_some()));
                if let Some(e) = e {
                    add(u32::from(e.placed));
                    add(u32::from(e.dead));
                    [e.age, e.score, e.since, e.counter].map(u32::from).into_iter().for_each(&mut add);
                }
            }
            for d in &f.doors {
                add(u32::from(d.state));
                add(d.turn.to_bits());
                d.shift.map(f32::to_bits).into_iter().for_each(&mut add);
            }
            for i in &f.items {
                [i.kind, i.left, i.amount].map(u32::from).into_iter().for_each(&mut add);
                i.at.map(f32::to_bits).into_iter().for_each(&mut add);
            }
            (&f.melee.fight, &f.melee.actors[..])
        } else {
            (&self.fight, &self.fight.p[..])
        };
        add(sim.rand.seed);
        add(sim.rand.g2);
        sim.breaks.hidden().for_each(&mut add);
        for p in actors {
            [p.mv, p.frame, p.health as u32, u32::from(p.facing), u32::from(p.yaw), u32::from(p.right), u32::from(p.borrowed), u32::from(p.hit_lock), p.input_phase].into_iter().for_each(&mut add);
            p.hips.into_iter().chain(p.root).map(f32::to_bits).for_each(&mut add);
        }
        h
    }

    /// Characters `ids` (the pack's fighters' numbers) as picked with `buttons` (1-4, [`costume`]: P1 first) from the
    /// game root `root`.
    /// Fighter `id`'s model and list in the costume `button` picks (another than `other`, the other side's when the
    /// same fighter), and that costume.
    pub fn load_fighter(root: &Path, id: usize, button: u8, other: Option<usize>) -> Result<(Arc<Character>, Arc<MoveList>, usize)> {
        let mut ch = Character::load(&root.join(format!("t4/fighters/{id:02}.glb")))?;
        anyhow::ensure!(!ch.clips.is_empty(), "Tekken 4 fighter {id}: no motions");
        let mut list = MoveList::load(&root.join(format!("t4/fighters/{id:02}.json"))).with_context(|| format!("Tekken 4 fighter {id}"))?;
        let k = costume(&list, id, button, other);
        // another costume: its model with the first's clips, its own percent
        if let Some(c) = list.costumes.get(k).filter(|_| k > 0) {
            let file = c.file.as_ref().with_context(|| format!("Tekken 4 fighter {id}: costume {k} is never offered"))?;
            let mut other = Character::load(&root.join(file))?;
            other.take_clips(&ch);
            (ch, list.scale) = (other, c.scale.unwrap_or(list.scale));
            list.roster = c.roster.or(list.roster);
        }
        // (the normals a thousand times: the placement's 1 / 1000 for the nodes' mm scales them too, and the
        // lights take them as they come, unit as VU1's)
        ch.vertices.iter_mut().for_each(|v| v.normal = v.normal.map(|n| n * tekken::UNITS));
        list.skeleton = ch.t4_skeleton();
        Ok((Arc::new(ch), Arc::new(list), k))
    }

    pub fn load(root: &Path, ids: [usize; 2], buttons: [u8; 2], floor: Option<Arc<kumite_sim::Floor>>, ground: Arc<Vec<Vec3>>) -> Result<Self> {
        let mut first = None;
        let mut one = |id: usize, button: u8| -> Result<(Arc<Character>, Arc<MoveList>, usize)> {
            let r = Self::load_fighter(root, id, button, first.filter(|f: &(usize, usize)| f.0 == id).map(|f| f.1))?;
            first = Some((id, r.2));
            Ok(r)
        };
        let a = one(ids[0], buttons[0])?;
        let b = one(ids[1], buttons[1])?;
        // (the water's surface is drawn, not stood on: the feet go through it to the floor, 0x18AC68's flag 1; none of
        // what is drawn in the water: Jungle's waves 10..70 mm over its water's 160, its bed under P2's floor, the PS2
        // standing both on theirs, GS dump t4fx23)
        let ground = match &floor {
            Some(fl) if !fl.water.is_empty() => {
                let dry = |t: &&[Vec3; 3]| fl.water((t[0] + t[1] + t[2]) * (tekken::UNITS / 3.0)).is_none();
                Arc::new(ground.as_chunks::<3>().0.iter().filter(dry).flatten().copied().collect())
            }
            _ => ground,
        };
        let mut f = Self::new([a.0, b.0], [a.1, b.1], floor, ground);
        // (without them the fight plays silent, bannerless)
        f.data = ids.map(|id| Arc::new(RoundData::load(root, id)));
        f.costume = [a.2 as u8, b.2 as u8];
        for (k, id) in ids.into_iter().enumerate() {
            (f.swing[k], f.cloth[k]) = f.data[k].attachments(id, f.costume[k] as usize);
        }
        f.ui = Arc::new(kumite_sim::data::load::<Value>(&root.join("t4/ui/hud.json")).map(|h| h["banners"].clone()).map_err(|e| log::warn!("Tekken 4's fight UI: {e:#}")).unwrap_or_default());
        f.se = Arc::new(kumite_sim::data::load(&root.join("t4/sound/se.json")).map_err(|e| log::warn!("Tekken 4's SE: {e:#}")).unwrap_or_default());
        // (without it the CPU plays with no parameters: never by chance)
        f.cpu_data = Arc::new(kumite_sim::t4::cpu::Data::load(&root.join("t4/cpu.json")).map_err(|e| log::warn!("Tekken 4's CPU: {e:#}")).unwrap_or_default());
        let events: kumite_sim::t4::CameraEvents = kumite_sim::data::load(&root.join("t4/camera.json")).map_err(|e| log::warn!("Tekken 4's event cameras: {e:#}")).unwrap_or_default();
        f.camera_events = Arc::new(kumite_sim::t4::CameraEvents { floor: f.floor.clone(), ..events });
        f.fight.camera_events = f.camera_events.clone();
        f.root = root.to_path_buf();
        f.effects = tekken::t4::fx::Effects::new(tekken::t4::fx::Data::load(root));
        for (k, c) in [(0, a.2), (1, b.2)] {
            if let Some(slot) = f.data[k].costumes.get(c).map(|o| o.slot) {
                f.effects.set_attacker(k, root, slot);
            }
        }
        f.phase = Phase::Intro(0, 0);
        Ok(f)
    }

    fn new(characters: [Arc<Character>; 2], lists: [Arc<MoveList>; 2], floor: Option<Arc<kumite_sim::Floor>>, ground: Arc<Vec<Vec3>>) -> Self {
        let clips = [0, 1].map(|k| lists[k].motions.keys().filter_map(|&w| Some((w, characters[k].clip(&w.to_string())?))).collect());
        let bones = [0, 1].map(|k| (0..).map_while(|f| characters[k].nodes.iter().position(|n| n.name == format!("bone_{f:03}"))).collect());
        let parents = [0, 1].map(|k| characters[k].nodes.iter().map(|n| n.parent).collect());
        let cross = lists[0].character != lists[1].character;
        let lent = [0, 1].map(|k| if cross { Arc::new(lists[1 - k].lent(lists[k].clone())) } else { lists[1 - k].clone() });
        let mut f = Self {
            characters,
            lists,
            lent,
            cross,
            fight: Fight::default(),
            clips: Arc::new(clips),
            bones,
            parents,
            floor,
            place: Mat4::IDENTITY,
            crossover_floor: 0.0,
            crossover_scale: 1.0,
            ground,
            ground_index: Default::default(),
            soles: Default::default(),
            centre: [0.0; 2],
            facing: 0x4000,
            spots: None,
            phase: Phase::Start(0),
            round: 1,
            wins: [0; 2],
            clock: ROUND_FRAMES,
            rounds_to_win: ROUNDS_TO_WIN,
            round_frames: ROUND_FRAMES,
            max_health: kumite_sim::t4::HEALTH,
            start_health: [kumite_sim::t4::HEALTH; 2],
            ended: [0; 2],
            rise: 0,
            root: PathBuf::new(),
            ui: Arc::default(),
            se: Arc::default(),
            data: Default::default(),
            sounds: Vec::new(),
            banners: Vec::new(),
            heard: [(0, 0); 2],
            voice_wait: [0; 2],
            history: VecDeque::new(),
            replay_cam: Default::default(),
            result_cam: None,
            ko_shot: 0,
            area: 0,
            survival: false,
            seed: 0,
            shot: None,
            practice: false,
            drill: None,
            costume: [0; 2],
            damage: (0, 0),
            marks: Vec::new(),
            lines: [0; 3],
            combo: Default::default(),
            said: [(0, 0); 8],
            show_loser: false,
            aspect: 4.0 / 3.0,
            solo: false,
            walls: Arc::new([]),
            swing: Default::default(),
            cloth: Default::default(),
            swung: 0,
            cpu: None,
            cpu_data: Arc::default(),
            camera_events: Arc::default(),
            effects: Default::default(),
            debris: Default::default(),
            sparked: 0,
            stage: 0,
            wind: Default::default(),
            brawl: None,
            force: None,
            hidden: [false; 2],
            extra: Default::default(),
            paired: Default::default(),
        };
        f.fight = f.start_fight();
        f
    }

    /// The fight as PRACTICE plays it: at once, P2 practice's dummy; `start`: where a PCSX2 state has them instead of the
    /// arena's start.
    pub fn practice(&mut self, start: Option<Start>) {
        let mut fight = {
            let this = &*self;
            let l = [&*this.lists[0], &*this.lists[1]];
            match start {
                // (a PCSX2 state: P1 at its root in its stance's frame, whose drift puts the hips a metre off on state
                // 60; P2's hips where the state has them, in its stance's frame; its camera, else one restarted on them)
                Some(Start { root, facing, frame, hips, camera, frame2, rise }) => {
                    let mut f = Fight::new(l, root, facing, START, false);
                    f.p[0].at_frame(frame);
                    let p = &mut f.p[1];
                    if frame2 != 0 {
                        p.at_frame(frame2);
                        p.pose(l[1]);
                    }
                    p.shift([hips[0] - p.hips[0], hips[1] - p.hips[2]]);
                    match camera {
                        Some((place, at, yaw, pitch)) => f.set_camera(place, at, yaw, pitch, rise),
                        None => f.restart_camera(l, eye_floor(this.floor.as_deref(), &f)),
                    }
                    f
                }
                None => Fight::new(l, this.start_root(), this.facing, START, false),
            }
        };
        if start.is_none() {
            self.on_spots(&mut fight);
        }
        fight.dummy = true;
        fight.camera_events = self.camera_events.clone();
        fight.practice_camera();
        fight.set_walls(self.walls.clone());
        fight.set_breaks(self.fight.breaks.clone());
        (self.fight, self.phase, self.practice) = (fight, Phase::Fight, true);
    }

    /// TRAINING (0x1D4200): the intros and the round's start (PCSX2 t4eng28: READY? before the clock), then practice's
    /// dummy with P1's drill, drill 1 for Violet in her costumes 1 / 2 (0x1B7608), else drill 0; none without drills (an
    /// older pack).
    pub fn training(&mut self) {
        self.practice = true;
        let costume = self.costume[0];
        let l = &self.lists[0];
        let d = usize::from(l.character == 15 && costume < 2);
        self.drill = l.training.drills.get(d).map(|&[start, _]| Drill { start: usize::from(start), at: usize::from(start), ..Drill::default() });
    }

    /// A frame of TRAINING's drill (0x1D4318): the clock; past the lead-in, the row P1's moves last finished (+0x2D4) if it
    /// is the one to do (sound 0x10A9; the last: the drill's time), then forgotten, as once P1's move's last active frame
    /// (+0x31) is past; both full health.
    fn step_drill(&mut self) {
        let Some(d) = self.drill.as_mut() else { return };
        let t = &self.lists[0].training;
        let p = &mut self.fight.p[0];
        let mut done = false;
        if d.time.is_none() {
            d.frames = (d.frames + 1).min(0x57F39);
            if p.row != -1 && d.frames >= DRILL_LEAD && t.at(d.at) == p.row as u16 {
                d.at += 1;
                if t.at(d.at) == 0 {
                    d.time = Some(d.frames - DRILL_LEAD);
                }
                p.row = -1;
                done = true;
            }
        }
        if (self.lists[0].word(p.mv, 12).unwrap_or(0) >> 8 & 0xFF) < p.frame {
            p.row = -1;
        }
        for p in &mut self.fight.p {
            p.health = self.max_health;
        }
        if done {
            self.se_id(0x10A9);
        }
    }

    /// PRACTICE as a PCSX2 trace starts it (t4eng14's ps/placed.py): the area's `spots`, each side at its stance's
    /// `frames` (Christie's sways).
    pub fn practice_trace(&mut self, spots: [f32; 4], frames: [u32; 2]) {
        self.set_area(spots);
        self.practice(None);
        for (p, f) in self.fight.p.iter_mut().zip(frames) {
            p.at_frame(f);
        }
    }

    fn start_fight(&self) -> Fight {
        let mut f = self.start_at(self.start_root(), self.facing, START);
        self.on_spots(&mut f);
        // (0x1989D8: the carried health, 0 or past full health full)
        for (p, h) in f.p.iter_mut().zip(self.start_health) {
            p.health = if (1..=self.max_health).contains(&h) { h } else { self.max_health };
            p.max_health = self.max_health;
        }
        f
    }

    /// P1's root at the round's start: its area's spot, else [`START`] / 2 back from the middle.
    fn start_root(&self) -> [f32; 2] {
        if let Some(s) = self.spots {
            return [s[0], s[1]];
        }
        let u = self.forward();
        [self.centre[0] - u[0] * START / 2.0, self.centre[1] - u[1] * START / 2.0]
    }

    /// P2's root on its area's spot (0x1A7760: both roots on the record's), the fight camera started where they stand.
    fn on_spots(&self, f: &mut Fight) {
        if let Some(s) = self.spots {
            let r = f.p[1].root;
            f.p[1].shift([s[2] - r[0], s[3] - r[1]]);
        }
        f.restart_camera([&*self.lists[0], &*self.lists[1]], eye_floor(self.floor.as_deref(), f));
    }

    /// P1's facing as x / z.
    fn forward(&self) -> [f32; 2] {
        use kumite_sim::detmath::DetMath;
        let a = f32::from(self.facing) / 10430.378;
        [a.dsin(), a.dcos()]
    }

    /// The fight area (the arena's POS record, 0x1A7760: P1's spot x, z, P2's, mm) the fights start in: its middle,
    /// P1 facing P2's spot.
    pub fn set_area(&mut self, spots: [f32; 4]) {
        use kumite_sim::detmath::DetMath;
        let d = [spots[2] - spots[0], spots[3] - spots[1]];
        self.centre = [(spots[0] + spots[2]) / 2.0, (spots[1] + spots[3]) / 2.0];
        self.facing = (d[0].datan2(d[1]) * 10430.378).round() as i32 as u16;
        self.spots = Some(spots);
        self.fight = self.start_fight();
    }

    /// Both in the stance, P1's root at `at` facing `facing`, P2's hips `dist` mm before.
    fn start_at(&self, at: [f32; 2], facing: u16, dist: f32) -> Fight {
        let l = [&*self.lists[0], &*self.lists[1]];
        let mut f = Fight::new(l, at, facing, dist, true);
        f.set_walls(self.walls.clone());
        f.set_breaks(self.fight.breaks.clone());
        f.practice_camera();
        f.camera_events = self.camera_events.clone();
        // (rand() runs on through the rounds; a new CPU's from the outcomes' seed)
        f.rand = if self.cpu.is_some() && self.fight.cpu.is_none() { self.new_rand() } else { self.fight.rand.clone() };
        if let Some((sides, level)) = self.cpu {
            let mut cpu = self.fight.cpu.as_deref().cloned().unwrap_or_else(|| self.new_cpu());
            cpu.start(&mut f.rand, [&f.p[0], &f.p[1]], l, level);
            (f.cpu, f.cpu_sides, f.cpu_mode) = (Some(Box::new(cpu)), sides, level.mode);
        }
        f
    }

    fn new_cpu(&self) -> Cpu {
        Cpu { data: self.cpu_data.clone(), ..Default::default() }
    }

    fn new_rand(&self) -> kumite_sim::t4::cpu::Rand {
        kumite_sim::t4::cpu::Rand { seed: self.seed, ..Default::default() }
    }

    /// The CPU plays `sides` (none: players only) with the game at `level` (its mode, difficulty and stage): from
    /// this fight's round on.
    pub fn set_cpu(&mut self, sides: [bool; 2], level: Level) {
        if self.cpu == Some((sides, level)) {
            return;
        }
        self.set_extra_cpu(sides, level);
        self.cpu = (sides != [false; 2]).then_some((sides, level));
        if self.fight.cpu.is_none() && self.cpu.is_some() {
            let l = [&*self.lists[0], &*self.lists[1]];
            let mut cpu = self.new_cpu();
            self.fight.rand = self.new_rand();
            cpu.start(&mut self.fight.rand, [&self.fight.p[0], &self.fight.p[1]], l, level);
            self.fight.cpu = Some(Box::new(cpu));
        }
        (self.fight.cpu_sides, self.fight.cpu_mode) = (sides, level.mode);
    }

    /// Arena `stage` (the pack's number, as the PS2's 0x35A45C): its dust's kinds and its wind (0x1B2258, from its
    /// start).
    pub fn set_stage(&mut self, stage: usize) {
        self.stage = stage;
        Arc::make_mut(&mut self.camera_events).stage = stage;
        self.fight.camera_events = self.camera_events.clone();
        self.wind = tekken::t4::wind::Wind::load(&self.root, stage);
    }

    /// The arena's wall quads (fight space, mm) for this fight and the next ones.
    pub fn set_walls(&mut self, walls: Arc<[kumite_sim::t4::Wall]>) {
        self.fight.set_walls(walls.clone());
        self.walls = walls;
    }

    /// The arena's breakable objects (the pack's `t4_breaks`), whole: as each round leaves them for the next (PCSX2,
    /// VS: a broken column stays broken in round 2).
    pub fn set_breaks(&mut self, breaks: kumite_sim::breaks::Breaks) {
        self.fight.set_breaks(breaks);
    }

    /// The breakable objects as the fight shown has them.
    pub fn breaks(&self) -> &kumite_sim::breaks::Breaks {
        &self.shown().breaks
    }

    /// The list side `k` plays now (its own, or its opponent's lent to it).
    fn list(&self, k: usize) -> &MoveList {
        if self.cross && self.shown().p[k].borrowed {
            &self.lent[k]
        } else {
            &self.lists[k]
        }
    }

    /// The model's scale (its percent).
    fn scale(&self, k: usize) -> f32 {
        self.lists[k].scale.clamp(50.0, 200.0) / 100.0
    }

    /// Side `k`'s node pose in motion word `w` at sample `s` (the rest pose when the glb lacks the motion).
    fn node_pose(&self, k: usize, w: u32, s: u32) -> Vec<Mat4> {
        let ch = &self.characters[k];
        match self.clips[k].get(&w) {
            Some(&c) => ch.pose(c, s as usize, false),
            None => ch.pose(0, 0, false),
        }
    }

    /// Side `k`'s node pose and placement this frame (its feet on the floor as the rules put them, 0x187808), its
    /// attachments swung.
    pub fn pose(&self, k: usize) -> (Vec<Mat4>, Mat4) {
        if let Some(p) = self.paired_pose(k) {
            return (p, Mat4::IDENTITY);
        }
        if let Some(p) = self.extra_pose(k) {
            return p;
        }
        let (mut pose, place) = self.rigid_pose(k);
        if let Some(s) = self.swing.get(k) {
            s.apply(&self.bones[k], &mut pose, Mat4::from_scale(Vec3::splat(tekken::UNITS)) * place);
        }
        (pose, place)
    }

    /// A draw pair can contain two allies. Follow the actual opponent or throw partner
    /// before splitting the melee into render pairs and recording its replay.
    fn track_melee(&self, m: &mut kumite_sim::t4::melee::Melee, visible: impl Fn(usize) -> bool) {
        let floor = |f: &kumite_sim::t4::Fighter| self.floor.as_ref().map_or(0.0, |fl| f.floor_at(fl, Vec3::from(f.hips)));
        for i in 0..m.actors.len() {
            let j = m.facing(i);
            let live = m.actors[i].health > 0 && visible(i) && !matches!(self.phase, Phase::Result(..) | Phase::Won(_));
            let target = m.actors.get(j).filter(|_| live && j != i && visible(j)).map(|o| {
                let mut h = o.bone(4);
                h[1] += floor(o) - floor(&m.actors[i]);
                h
            });
            m.actors[i].track_head(target);
        }
    }

    /// Side `k`'s node pose and placement this frame, its attachments as the model holds them.
    fn rigid_pose(&self, k: usize) -> (Vec<Mat4>, Mat4) {
        let f = &self.shown().p[k];
        let ch = &self.characters[k];
        // (sample frame - 1 shows move frame f, 0x1833D0)
        let (w, s) = (self.list(k).motion_of(f.motion_move()), f.frame.saturating_sub(1));
        // (a move of the opponent's list: its motion on my bones)
        let lent = (self.cross && f.borrowed).then(|| self.clips[1 - k].get(&w)).flatten();
        let mut pose = match lent {
            Some(&c) => ch.pose_from(&self.characters[1 - k], c, s as usize, false),
            None => self.node_pose(k, w, s),
        };
        let y = self.floor_y(k);
        let (facing, yaw) = (f32::from(f.facing) * std::f32::consts::TAU / 65536.0, f32::from(f.yaw) * std::f32::consts::TAU / 65536.0);
        // (track 0 turned by the facing, the body by its turn +0x7E, 0x183840)
        let t0 = Vec3::new(f.track0[0], 0.0, f.track0[1]);
        let at = Vec3::new(f.root[0], y, f.root[1]) + Quat::from_rotation_y(facing) * t0 - Quat::from_rotation_y(yaw) * t0;
        // (the glb's nodes are in mm: its root's 0.001 is not one `Character` keeps; the model's percent scales the
        // roots' tracks only, as the rules' pose, the bones and the mesh drawn by them not (0x182CC8))
        let more = self.bones[k].first().and_then(|&n| pose.get(n)).map_or(Vec3::ZERO, |m| m.w_axis.truncate()) * (self.scale(k) - 1.0);
        let place = Mat4::from_scale_rotation_translation(Vec3::splat(1.0 / tekken::UNITS), Quat::from_rotation_y(yaw), at / tekken::UNITS) * Mat4::from_translation(more);
        // the bones as the rules posed them (their look-at, 0x18B5E8, turns the body, neck and head after the motion's
        // pose), the nodes under them carried along
        let to_model = place.inverse() * Mat4::from_scale(Vec3::splat(1.0 / tekken::UNITS)) * Mat4::from_translation(Vec3::Y * y);
        let old = pose.clone();
        let mut ruled = vec![false; pose.len()];
        for (&n, m) in self.bones[k].iter().zip(f.facing_mats(self.list(k)).iter().skip(1)) {
            if let (Some(p), Some(r)) = (pose.get_mut(n), ruled.get_mut(n)) {
                (*p, *r) = (to_model * Mat4::from_cols_array_2d(m), true);
            }
        }
        for n in 0..pose.len() {
            let mut a = self.parents[k].get(n).copied().flatten();
            while let Some(p) = a.filter(|&p| !ruled.get(p).copied().unwrap_or(true)) {
                a = self.parents[k].get(p).copied().flatten();
            }
            if let (Some(false), Some(a)) = (ruled.get(n), a) {
                let moved = pose.get(a).zip(old.get(a)).map(|(now, was)| *now * was.inverse());
                if let (Some(d), Some(p)) = (moved, pose.get_mut(n)) {
                    *p = d * *p;
                }
            }
        }
        // Force has already placed the feet in the simulation (0x187808).
        let place = if self.ground.is_empty() || f.force {
            place
        } else {
            tekken::feet::plant_cached(ch, &[], LEGS, PELVIS, &mut pose, place, self.ground_index.surface(&self.ground), y / tekken::UNITS, Some(&self.soles[k]))
        };
        tekken::t4::rig::apply_helpers(&mut pose, &self.bones[k], &self.parents[k]);
        // the fingers by the hands' poses (file bones 54-68 the left, 69-83 the right mirrored per joint: 0x184028)
        if !self.lists[k].hands.is_empty() {
            let old = pose.clone();
            for (side, first) in [(0, 54), (1, 69)] {
                for (i, q) in f.hand[side].iter().enumerate() {
                    let [x, y, z, w] = *q;
                    let q = match (side, i % 3) {
                        (0, _) => Quat::from_xyzw(x, y, z, w),
                        (_, 0) => Quat::from_xyzw(-x, y, -z, w),
                        _ => Quat::from_xyzw(x, -y, -z, w),
                    };
                    let Some(&n) = self.bones[k].get(first + i) else { continue };
                    let Some(p) = self.parents[k].get(n).copied().flatten() else { continue };
                    let (Some(&was), Some(&up), Some(&me)) = (old.get(p), pose.get(p), old.get(n)) else { continue };
                    let t = (was.inverse() * me).w_axis.truncate();
                    if let Some(m) = pose.get_mut(n) {
                        *m = up * Mat4::from_rotation_translation(q.normalize(), t);
                    }
                }
            }
        }
        tekken::t4::face::apply(ch, &self.bones[k], &f.face, &mut pose);
        (pose, place)
    }

    /// Foreign throw poses replace the native body tracks, but their skinned
    /// shoulders, forearms and wrists still need T4's procedural helper solve.
    pub(crate) fn crossover_helpers(&self, pose: &mut [Mat4]) {
        tekken::t4::rig::apply_helpers(pose, &self.bones[0], &self.parents[0]);
    }

    /// The fight's floor height (mm) under side `k`'s hips.
    fn floor_y(&self, k: usize) -> f32 {
        let p = &self.shown().p[k];
        let h = p.hips;
        // (the highest floor polygon under them in TEKKEN FORCE, 0x189D18: the sim's heights are over it)
        self.floor.as_ref().map_or(self.crossover_floor, |fl| p.floor_at(fl, Vec3::new(h[0], 0.0, h[2]) * self.crossover_scale) / self.crossover_scale)
    }

    /// The floor (m) a camera's eye at `p` (m) stays 200 mm over on this arena ([`kumite_sim::t4::camera_floor`], in
    /// the PS2's place: [`Self::place`]).
    fn camera_floor(&self, p: Vec3) -> f32 {
        let up = self.place.w_axis.y;
        let eye = || self.floor.as_ref().map_or(0.0, |fl| fl.eye(p * tekken::UNITS, f32::INFINITY) / tekken::UNITS - up) * tekken::UNITS;
        let ps2 = self.place.inverse().transform_point3(p) * tekken::UNITS;
        kumite_sim::t4::camera_floor(self.stage, ps2.into(), eye) / tekken::UNITS + up
    }

    /// [`Self::camera_floor`] in the camera's frame (mm, the lower floor under the two at 0).
    fn fight_camera_floor(&self) -> impl Fn([f32; 3]) -> f32 + '_ {
        let ground = self.floor_y(0).min(self.floor_y(1));
        move |p| self.camera_floor((Vec3::from(p) + Vec3::Y * ground) / tekken::UNITS) * tekken::UNITS - ground
    }

    /// Both hips (m).
    pub fn hips(&self) -> [Vec3; 2] {
        [0, 1].map(|k| {
            let h = self.shown().p[k].hips;
            Vec3::new(h[0], h[1] + self.floor_y(k), h[2]) / tekken::UNITS
        })
    }

    /// Both hips' places on the floor under them (m).
    pub fn grounds(&self) -> [Vec3; 2] {
        [0, 1].map(|k| {
            let h = self.shown().p[k].hips;
            Vec3::new(h[0], self.floor_y(k), h[2]) / tekken::UNITS
        })
    }

    /// Is side `k` on the screen's left (the fight camera's screen side, 0x216E30)?
    pub fn on_left(&self, k: usize) -> bool {
        !self.shown().p[k].right
    }

    /// Side `k`'s hit level +0x154.
    pub fn level(&self, k: usize) -> u16 {
        self.fight.p[k].level()
    }

    /// One frame: each side's pad (screen directions).
    /// Advance only the T4 actor. The crossover owns contacts and round flow.
    pub fn crossover_step(&mut self, pad: Pad, other: &kumite_sim::crossover::View, axis: Vec3) {
        self.sounds.clear();
        let mut local = other.clone();
        local.position /= self.crossover_scale;
        local.position.y -= self.crossover_floor / tekken::UNITS;
        local.head = local.head.map(|h| h / self.crossover_scale - Vec3::Y * (self.crossover_floor / tekken::UNITS));
        self.fight.crossover_step(&self.lists[0], &self.lists[1], pad, &local, axis);
        // Rigs without a head marker still report whether their fighter is down.
        let target = local.head.unwrap_or_else(|| local.position + Vec3::Y * if local.down { 0.2 } else { 1.65 });
        self.fight.p[0].track_head(matches!(self.phase, Phase::Fight).then(|| (target * tekken::UNITS).to_array()));
        // (the CPU's stand-in is silent: the foreign fighter's sounds are its own game's)
        self.heard[1] = (self.fight.p[1].mv, self.fight.p[1].frame);
        self.move_sounds();
        self.step_shot();
    }

    pub fn crossover_preparation_frames(&self) -> u32 {
        self.ui["timeline"]["control"].as_u64().unwrap_or(151).clamp(1, 900) as u32
    }

    pub fn crossover_floor(&self) -> f32 {
        self.crossover_floor / tekken::UNITS * self.crossover_scale
    }

    pub fn crossover_begin_throw(&mut self, other: &kumite_sim::crossover::View) {
        let yaw = (other.forward.x.atan2(other.forward.z) * 65536.0 / std::f32::consts::TAU) as i32 as u16;
        self.fight.p[1] = kumite_sim::t4::Fighter::new(&self.lists[1], [other.position.x * tekken::UNITS / self.crossover_scale, other.position.z * tekken::UNITS / self.crossover_scale], yaw, false);
        self.fight.p[1].health = (other.health * kumite_sim::t4::HEALTH + 9999) / 10000;
        self.fight.crossover_link_grab([&self.lists[0], &self.lists[1]], 0);
    }

    pub fn crossover_pair_step(&mut self, pads: [Pad; 2]) {
        self.sounds.clear();
        let bits = [0, 1].map(|i| pad_bits(if self.fight.p[i].crossover_recovered(self.list(i)) { Pad::default() } else { pads[i] }, i == 0));
        self.fight.step_lent([&self.lists[0], &self.lists[1]], [&self.lent[0], &self.lent[1]], bits);
        self.move_sounds();
        self.track_pair();
        // Slot one's motion belongs to the throw; its voice belongs to the
        // foreign fighter, which the shared match resolves separately.
        self.sounds.retain(|s| s.voice != Some(42));
        self.step_chains();
    }

    pub fn crossover_partner_view(&self) -> kumite_sim::crossover::View {
        self.crossover_view(1)
    }

    pub fn crossover_pair_recovered(&self) -> bool {
        (0..2).all(|i| self.fight.p[i].crossover_recovered(self.list(i)))
    }

    pub fn crossover_pair_connected(&self) -> bool {
        (0..2).any(|i| self.fight.p[i].crossover_paired(self.list(i)))
    }

    pub fn crossover_release(&mut self, position: Vec3, facing: Vec3, health: i32, down: bool) {
        let yaw = (facing.x.atan2(facing.z) * 65536.0 / std::f32::consts::TAU) as i32 as u16;
        self.fight.p[0] = kumite_sim::t4::Fighter::new(&self.lists[0], [position.x * tekken::UNITS / self.crossover_scale, position.z * tekken::UNITS / self.crossover_scale], yaw, true);
        self.fight.p[0].health = (health * kumite_sim::t4::HEALTH + 9999) / 10000;
        self.crossover_set_floor(position.y);
        if down {
            self.fight.p[0].crossover_down(&self.lists[0]);
        }
    }

    pub fn crossover_set_floor(&mut self, floor: f32) {
        self.crossover_floor = floor * tekken::UNITS / self.crossover_scale;
    }

    pub(crate) fn crossover_snapshot(&self) -> CrossoverSnapshot {
        CrossoverSnapshot { fighter: self.fight.p[0].clone(), swing: self.swing[0].clone(), cloth: self.cloth[0].clone(), swung: self.swung, floor: self.crossover_floor }
    }

    pub(crate) fn crossover_restore(&mut self, frame: &CrossoverSnapshot) {
        self.fight.p[0] = frame.fighter.clone();
        self.swing[0] = frame.swing.clone();
        self.cloth[0] = frame.cloth.clone();
        self.swung = frame.swung;
        self.crossover_floor = frame.floor;
    }

    pub(crate) fn crossover_visual_step(&mut self) {
        self.step_chains();
    }

    pub fn crossover_impacts_for(&mut self, seat: usize, hits: &[kumite_sim::crossover::Contact]) {
        for h in hits {
            if h.attacker == seat {
                self.hit_sounds([Some((h.attack.native_damage.max(0) as u32, h.blocked)), None]);
            } else {
                if !h.blocked {
                    self.damage_voice(0, (h.attack.damage * kumite_sim::t4::HEALTH / 10000).max(0) as u32);
                }
                self.se_id(if h.blocked { 0x16 } else { 0x12 });
            }
        }
    }

    pub fn crossover_reset(&mut self, position: Vec3, facing: u16) {
        self.crossover_set_floor(position.y);
        self.phase = Phase::Fight;
        self.voice_wait = [0; 2];
        self.history.clear();
        (self.shot, self.result_cam) = (None, None);
        self.fight = self.start_at([position.x * tekken::UNITS / self.crossover_scale, position.z * tekken::UNITS / self.crossover_scale], facing, START);
        for s in &mut self.swing {
            s.reset();
        }
        for c in self.cloth.iter_mut().flatten() {
            c.reset();
        }
        self.swung = 0;
        self.step_chains();
    }

    pub fn crossover_pose_step(&mut self, other: &kumite_sim::crossover::View, axis: Vec3) {
        let f = &self.fight.p[0];
        let frames = self.lists[0].motions.get(&self.lists[0].motion_of(f.mv)).map_or(1, |m| m.frames);
        if f.frame < frames {
            self.crossover_step(Pad::default(), other, axis);
            self.step_chains();
            self.step_camera();
            if let Phase::Result(_, n) = &mut self.phase {
                *n += 1;
            }
        } else {
            self.sounds.clear();
        }
    }

    /// Both roles of a result animation, without combat input or round flow.
    pub(crate) fn crossover_victory_pair_step(&mut self) {
        let f = &self.fight.p[0];
        let frames = self.lists[0].motions.get(&self.lists[0].motion_of(f.mv)).map_or(1, |m| m.frames);
        if f.frame < frames {
            self.crossover_pair_step([Pad::default(); 2]);
            self.step_shot();
            self.step_camera();
            if let Phase::Result(_, n) = &mut self.phase {
                *n += 1;
            }
        } else {
            self.sounds.clear();
        }
    }

    pub fn crossover_intro(&mut self, position: Vec3, forward: Vec3) {
        self.crossover_reset(position, (forward.x.atan2(forward.z) * 65536.0 / std::f32::consts::TAU) as i32 as u16);
        self.phase = Phase::Intro(0, 0);
        self.play(0, "intro");
    }

    pub fn crossover_intro_step(&mut self, other: &kumite_sim::crossover::View, axis: Vec3) -> bool {
        self.crossover_step(Pad::default(), other, axis);
        self.step_chains();
        if let Phase::Intro(_, n) = &mut self.phase {
            *n += 1;
            return *n >= 900 || (*n >= 2 && self.fight.p[0].mv == self.lists[0].stance());
        }
        true
    }

    pub fn crossover_defeat(&mut self) -> u32 {
        self.phase = Phase::Result(Some(1), 0);
        self.shot = None;
        self.play(0, "lose");
        self.lists[0].motions.get(&self.lists[0].motion_of(self.fight.p[0].mv)).map_or(180, |m| m.frames)
    }

    pub fn crossover_victory(&mut self, other: &kumite_sim::crossover::View) -> (u32, bool) {
        self.phase = Phase::Result(Some(0), 0);
        self.wins[0] = self.rounds_to_win;
        self.shot = None;
        self.play(0, "win");
        let yaw = (other.forward.x.atan2(other.forward.z) * 65536.0 / std::f32::consts::TAU) as i32 as u16;
        self.fight.p[1] = kumite_sim::t4::Fighter::new(&self.lists[1], [other.position.x * tekken::UNITS / self.crossover_scale, other.position.z * tekken::UNITS / self.crossover_scale], yaw, false);
        self.fight.p[1].health = 0;
        let paired = self.fight.crossover_link_victory([&self.lists[0], &self.lists[1]]);
        // the match won's result camera (case 7, shot 6), as the round's flow picks it
        self.result_cam = kumite_sim::t4::ResultCamera::pick(7, &self.fight, [&*self.lists[0], &*self.lists[1]], self.stage, self.area, None, Some(0));
        if paired {
            self.crossover_pair_step([Pad::default(); 2]);
            self.place_shot();
        }
        // (its win move's length: T4 holds its last frame after it, 4152 runs under 180 frames)
        (self.lists[0].motions.get(&self.lists[0].motion_of(self.fight.p[0].mv)).map_or(180, |m| m.frames).min(600), paired)
    }

    fn record_frame(&mut self) {
        if self.history.len() == REPLAY_FRAMES {
            self.history.pop_front();
        }
        self.history.push_back(Arc::new(self.fight.clone()));
    }

    fn replay_banner(&mut self) {
        self.banners.push(Banner { text: "REPLAY".into(), palette: 18, kind: 2, x: Some(466.0), y: 392.0, s0: 1.0, hold: (2 * self.history.len() as u32).saturating_sub(2 * FADE), age: FADE });
    }

    fn replay_view(&self, ground: f32) -> (Vec3, Vec3, Option<f32>) {
        let (place, at) = self.replay_cam.view();
        let half = |deg: f32| (deg.to_radians() / 2.0).tan();
        let fov = 2.0 * (224.0 / 640.4927 * half(kumite_sim::t4::REPLAY_FOV) / half(50.0)).atan();
        (Vec3::from(place) / tekken::UNITS + Vec3::Y * ground, Vec3::from(at) / tekken::UNITS + Vec3::Y * ground, Some(fov))
    }

    pub fn step(&mut self, pads: [Pad; 2]) {
        self.sounds.clear();
        // (the names drawn last frame, one less: 0x1AAD98)
        self.said.iter_mut().for_each(|s| s.0 = s.0.saturating_sub(1));
        self.banners.iter_mut().for_each(|b| b.age += 1);
        self.banners.retain(|b| b.age < 2 * FADE + b.hold);
        // (the replay shows the past; the fight waits, and holds once the match's win move has run once: PCSX2 holds both
        // then, the loser back down in its lose move's second run)
        let held = match self.phase {
            // (behind CONTINUE? too: the loser stays down through the count, PCSX2 story t4eng11 ksheet)
            Phase::Won(_) => true,
            // (a TTT winner's win move is its own, not its stand-in's)
            Phase::Result(Some(w), n) if self.is_extra(w) => self.wins[w] >= self.rounds_to_win && n > 0 && !self.extra_busy(w),
            Phase::Result(Some(w), n) => self.wins[w] >= self.rounds_to_win && n >= self.list(w).motions.get(&self.list(w).motion_of(self.fight.p[w].mv)).map_or(u32::MAX, |m| m.frames),
            _ => false,
        };
        if !matches!(self.phase, Phase::Replay(..)) && !held {
            let control = matches!(self.phase, Phase::Fight);
            // (as from each side of the start: the fight reads them by its camera's screen side)
            let bits = [0, 1].map(|k| if control { pad_bits(pads[k], k == 0) } else { 0 });
            // PRACTICE's lines (0x1ACBA0) at the frame's start, on the frame before's hits (PCSX2: a frame after them)
            let [d, base] = self.fight.taken[1].map(|v| v.unsigned_abs() as f32);
            if d != 0.0 {
                let mut percent = if base != 0.0 { d * 100.0 / base } else { 0.0 };
                if self.fight.p[1].strong {
                    self.lines[0] = 120;
                }
                // (a clean hit counts against 2 / 3 of the undiluted damage: 150 % for one that dealt it all)
                if self.fight.p[1].clean && self.lists[0].word(self.fight.p[0].mv, 10).unwrap_or(0) & 0x20_0000 == 0 {
                    (self.lines[1], self.fight.p[1].clean) = (120, false);
                    let base = (base as i32 * 2 / 3) as f32;
                    percent = if percent == 100.0 {
                        150.0
                    } else if base != 0.0 {
                        d * 100.0 / base
                    } else {
                        0.0
                    };
                }
                self.damage = (d as u32, percent as u32);
            }
            if self.practice {
                self.fight.combo([&*self.lists[0], &*self.lists[1]], [&*self.lent[0], &*self.lent[1]], &mut self.combo);
            }
            let mut fight = std::mem::take(&mut self.fight);
            fight.cpu_control = control;
            for f in &mut fight.p {
                f.input_phase = match self.phase {
                    Phase::Fight => 2,
                    Phase::Start(_) => 1,
                    _ => 0,
                };
            }
            fight.eye_floor(eye_floor(self.floor.as_deref(), &fight));
            let hits;
            if self.extra.iter().any(Option::is_some) {
                self.fight = fight;
                hits = self.step_extra(pads, control);
            } else {
                {
                    let this = &*self;
                    let l = [&*this.lists[0], &*this.lists[1]];
                    hits = fight.step_lent(l, [&*this.lent[0], &*this.lent[1]], bits);
                }
                self.fight = fight;
            }
            if self.practice {
                // (0x1AAC20) a name takes a free slot for 120 frames, the others cut to 84 at most
                for i in 0..self.fight.p[0].named.len() {
                    let row = self.fight.p[0].named[i];
                    if let Some(k) = self.said.iter().position(|s| s.0 == 0) {
                        let cut = self.said.iter().map(|s| s.0.saturating_sub(84)).max().unwrap_or(0);
                        self.said.iter_mut().for_each(|s| s.0 = s.0.saturating_sub(cut));
                        self.said[k] = (120, row);
                    }
                }
            }
            self.move_sounds();
            for (k, hit) in hits.iter().enumerate() {
                if let Some((damage, false)) = hit {
                    self.damage_voice(1 - k, *damage);
                }
            }
            self.hit_sounds(hits);
            self.track_pair();
            if matches!(self.phase, Phase::Fight | Phase::Over(..)) {
                self.record_frame();
                self.keep_extras(true);
            }
        }
        if self.drill.is_some() {
            // (the drill's frames count once the fight runs: 0x197B48)
            if matches!(self.phase, Phase::Fight) {
                self.step_drill();
            } else {
                self.step_round();
                self.fight.dummy = true;
                self.fight.p[0].costume = self.costume[0];
            }
        } else if self.practice {
            // shortcut: health back in the stance, by eye; upgrade from practice's own rule (the pause menu's settings)
            for k in 0..2 {
                // (not while a hit's reaction is still to come: PCSX2 shows the damage through it)
                if self.fight.p[k].mv == self.lists[k].stance() && !self.fight.p[k].struck_now() {
                    self.fight.p[k].health = kumite_sim::t4::HEALTH;
                }
            }
        } else {
            self.step_round();
        }
        self.keep_extras(false);
        self.step_camera();
        self.step_shot();
        self.step_chains();
        self.step_effects();
    }

    /// P1's move names shown in PRACTICE: frames left and the row's name.
    pub fn said(&self) -> impl Iterator<Item = (u32, &str)> {
        self.said.iter().filter(|s| s.0 > 0).filter_map(|&(n, row)| Some((n, self.lists[0].rows.get(row)?.name.as_str())))
    }

    /// Spark `s` of a body standing on `y` (its list's `scale`) into the effects; `by` the side whose own effect an
    /// ATTACK spark shows (none: not shown).
    fn spark(&mut self, s: &kumite_sim::t4::Spark, y: f32, scale: f32, by: Option<usize>) {
        let at = Vec3::new(s.at[0] as f32, s.at[1] as f32 + y, s.at[2] as f32);
        if s.kind == kumite_sim::t4::Spark::DUST {
            self.effects.dust(at, self.stage);
        } else if s.kind == kumite_sim::t4::Spark::WALL_HIT {
            self.lines[2] = 120;
        } else if s.kind == kumite_sim::t4::Spark::WALL {
            self.effects.wall(at, s.dir[0] as u16, scale);
        } else if s.kind == kumite_sim::t4::Spark::ATTACK {
            if let Some(by) = by {
                self.effects.attack(by, at, s.dir);
            }
        } else {
            self.effects.spawn(usize::from(s.kind), at, s.dir, 0.0);
        }
    }

    /// The effects a frame: the shown frame's new ones (the replay's again as it shows them), then each particle.
    fn step_effects(&mut self) {
        // (a new mark shows its first look this frame)
        self.lines = self.lines.map(|n| n.saturating_sub(1));
        self.marks.retain_mut(|m| {
            m.age += 1;
            m.age < Mark::LIFE
        });
        let count = self.shown().frames();
        if count != self.sparked {
            for k in 0..2 {
                let y = self.floor_y(k);
                let sparks = self.shown().p[k].sparks.clone();
                // PRACTICE's level at a hit, a guard or a grab's touch (0x1A4780 / 0x1A485C -> 0x1AC2C0) by the attacker's
                // +0x154, the guarded one's ring and burst dim
                // shortcut: the PS2 asks +0x294 (ATTACK DATA, on by default) too; upgrade when the menu's settings reach it
                if let Some(s) = sparks.iter().find(|s| s.hit && matches!(s.kind, 0 | 5 | 7)).filter(|_| self.practice) {
                    let at = Vec3::new(s.at[0] as f32, s.at[1] as f32 + y, s.at[2] as f32);
                    self.marks.push(Mark { kind: Mark::kind(self.shown().p[1 - k].level()), at, guarded: s.kind == 5, age: 0 });
                }
                let scale = self.lists[k].scale / 100.0;
                for s in sparks {
                    // (the defender's sparks: the attacker's own effect is the other side's)
                    self.spark(&s, y, scale, Some(1 - k));
                }
                // the feet in the water and on the sand (0x2429C4): the toes (game bones 16, 20)
                let f = &self.shown().p[k];
                let toes = [16, 20].map(|b| {
                    let p = f.point(&self.lists[k], b, [0; 3]);
                    Vec3::new(p[0] as f32, p[1] as f32 + y, p[2] as f32)
                });
                let on = |fl: &kumite_sim::Floor, t: Vec3| (fl.under(t.with_y(0.0), y), fl.water(t));
                let under = toes.map(|t| self.floor.as_ref().map_or((y, None), |fl| on(fl, t)));
                let facing = f32::from(f.facing) * std::f32::consts::TAU / 65536.0;
                let wind = self.wind.at(toes[0].x, toes[0].z, 1.0);
                self.effects.feet(k, toes, under.map(|u| u.0), under.map(|u| u.1), facing, wind, self.stage);
            }
            // the breakable objects' effects (0x20D9E0: under 100 the particles at the record's place, along its z; else
            // the debris kind 100 less, 0x23FA80, over the floor under the record, and its sound)
            let fx: Vec<([f32; 3], [f32; 3], u32)> = (self.shown().breaks.fx.iter()).filter_map(|&(k, kind)| self.shown().breaks.records.get(k).map(|r| (r.at, r.z, kind))).collect();
            for (at, z, kind) in fx {
                if kind < 100 {
                    self.effects.spawn(kind as usize, Vec3::from(at), z.map(|v| (v * 1000.0) as i32), 0.0);
                    continue;
                }
                let s = self.crossover_scale;
                let floor = self.floor.as_ref().map_or(self.crossover_floor, |fl| fl.under(Vec3::new(at[0], 0.0, at[2]) * s, 0.0) / s);
                self.debris.spawn(kind as usize - 100, Vec3::from(at), Vec3::from(z), floor);
            }
            for id in self.debris.take_sounds() {
                self.se_id(id);
            }
            self.debris.step();
            self.sparked = count;
        }
        self.effects.step();
    }

    /// The attachments a frame after the pose (0x182B08), from rest again when a new fight or round starts (0x18DE48).
    fn step_chains(&mut self) {
        let count = self.shown().frames();
        // the arena's wind a step a frame (0x1B2328, before the fighters), each fighter's at its +0x14 (0x1B0DE0)
        for _ in self.swung.min(count)..count {
            self.wind.step();
        }
        for k in 0..2 {
            if !self.hidden[k] {
                let [x, z] = self.shown().p[k].anchor;
                // shortcut: the share +0x670 is 1 (0x1B2480 zeroes it for five characters' costumes in some modes, a move's
                // effect at 0x1C285C sets it to p / 4096), and the wind is taken while +0x4C is not 0 too
                self.step_attachments(k, self.wind.at(x, z, 1.0), count < self.swung);
            }
        }
        self.swung = count;
    }

    /// Advance one costume on the final body pose. Force partners sample the lead fight's arena wind.
    fn step_attachments(&mut self, k: usize, wind: Vec3, reset: bool) {
        let (pose, place) = self.rigid_pose(k);
        // shortcut: the floor under the hips stands in for the PS2's under the fighter (0x186C68 +0x4C)
        let floor = self.floor_y(k);
        let s = &mut self.swing[k];
        if reset {
            s.reset();
        }
        s.wind = wind;
        let world = Mat4::from_scale(Vec3::splat(tekken::UNITS)) * place;
        s.step(&self.characters[k], &self.bones[k], &pose, world, floor);
        // the cloth after it (0x193800), on the bone carrying it
        if let Some(c) = self.cloth[k].as_mut() {
            if reset {
                c.reset();
            }
            let m = self.bones[k].get(c.bone()).and_then(|&n| pose.get(n)).map_or(world, |m| world * *m);
            c.step(m, &s.bodies(), floor, wind);
        }
    }

    /// Side `k`'s cloth vertices as its last step left them, for its skinning matrices `skin` this frame: the first
    /// one's index and the vertices from it to the last (each cloth vertex its particle's place and normal in the
    /// space of the joint it is skinned to, the others as the model has them).
    pub fn cloth_vertices(&self, k: usize, skin: &[Mat4]) -> Option<(usize, Vec<kumite_assets::SkinVertex>)> {
        let (c, ch) = (self.cloth.get(k)?.as_ref()?, self.characters.get(k)?);
        let first = ch.particles.iter().map(|p| p.0).min()?;
        let last = ch.particles.iter().map(|p| p.0).max()?;
        let mut v = ch.vertices.get(first..=last)?.to_vec();
        for &(i, p) in &ch.particles {
            let (Some(out), Some((at, n))) = (v.get_mut(i - first), c.particle(p)) else { continue };
            let Some(inv) = skin.get(usize::from(out.joints[0])).map(|m| m.inverse()) else { continue };
            out.pos = inv.transform_point3(at / tekken::UNITS).to_array();
            out.normal = inv.transform_vector3(n).to_array();
        }
        Some((first, v))
    }

    /// The fight as it shows: the replay's past frame, else now.
    fn shown(&self) -> &Fight {
        match self.phase {
            Phase::Replay(_, n) => self.history.get(n as usize / 2).map(Arc::as_ref).unwrap_or(&self.fight),
            _ => &self.fight,
        }
    }

    /// Is side `k` drawn (an intro shows its fighter alone, the match's result its winner alone: PCSX2, VS Steve vs
    /// Paul on Airport, the loser's bones not posed from the result's first frame on and never on the screen)?
    pub fn visible(&self, k: usize) -> bool {
        if self.hidden.get(k).copied().unwrap_or(true) {
            return false;
        }
        if (self.brawl.is_some() && !matches!(self.phase, Phase::Intro(..))) || self.force.is_some() {
            return true;
        }
        match self.phase {
            Phase::Intro(j, _) => j == k,
            Phase::Won(w) if self.show_loser => w != k,
            Phase::Result(Some(w), _) | Phase::Won(w) if self.wins[w] >= self.rounds_to_win => w == k || self.fight.p[w].crossover_paired(self.list(w)),
            _ => true,
        }
    }

    /// Is the match won and its result's line (WINS, YOU WIN, ...) up? (PCSX2, VS: the select 5 s after it; TAG BRAWL's
    /// rounds by team.)
    pub fn match_won(&self) -> bool {
        let text = self.ui["timeline"]["result_text"].as_u64().unwrap_or(0) as u32;
        let wins = |w: usize| self.brawl.as_ref().map_or(&self.wins[..], |b| &b.wins[..]).get(w).copied().unwrap_or(0);
        match self.phase {
            Phase::Won(_) => true,
            Phase::Result(Some(w), n) => n >= text && wins(w) >= self.rounds_to_win,
            _ => false,
        }
    }

    /// Is the fight HUD up (not over the replay or the winner's pose)?
    pub fn hud_shown(&self) -> bool {
        !matches!(self.phase, Phase::Replay(..) | Phase::Result(..) | Phase::Won(_)) && !(self.brawl.is_some() && matches!(self.phase, Phase::Intro(..)))
    }

    /// The sounds of the frame each side's move came to (once a frame): its own files, its voice lines or the
    /// opponent's (0xBB).
    fn move_sounds(&mut self) {
        for k in 0..2 {
            let f = &self.fight.p[k];
            if (f.mv, f.frame) == self.heard[k] || !self.visible(k) {
                continue;
            }
            self.heard[k] = (f.mv, f.frame);
            let random_attack = f.voice_attack(self.list(k));
            self.voice_wait[k] = self.voice_wait[k].saturating_sub(1);
            // the sound list's (0x226318): kinds 2 / 3 at frame 1 a line of mine (bank 2 / 3; while I stand), kind 6
            // at the first active frame (+0x30) its SE
            // kind 6: SE id or id - 1 (PCSX2); random attack commands follow
            // the explicit list (0x22697c), with the native half-rate gate.
            let (mv, frame, alive) = (f.mv, f.frame, f.health > 0);
            let first = self.list(k).word(mv, 12).unwrap_or(0) & 0xFF;
            let list = self.list(k).sound_list(mv).to_vec();
            // (a listed line is the move's one: PCSX2 says Steve's 1 + 2's line 2 / 7 once, at frame 1, not again at its
            // command's frame 3)
            let voiced = list.iter().any(|v| matches!(v >> 12, 2 | 3));
            for v in list {
                match (v >> 12, v & 0xFFF) {
                    (2 | 3, i) if frame == 1 && alive => self.line(k, v >> 12, i),
                    (6, id) if frame == first => {
                        let r = self.random();
                        self.se_id(id - (id > 0 && r & 1 != 0) as u16);
                    }
                    _ => {}
                }
            }
            if random_attack && !voiced && self.voice_wait[k] == 0 && alive && self.random() & 1 != 0 {
                self.random_voice(k, 0);
            }
            let f = &self.fight.p[k];
            let Some(list) = self.data[k].sounds.get(&f.mv.to_string()) else { continue };
            for e in list.iter().filter(|e| e[0].as_u64() == Some(u64::from(f.frame))) {
                let (file, volume) = match e[1].as_str() {
                    Some("file") => (e[2].as_str().map(str::to_string), e[3].as_f64().unwrap_or(1.0) as f32),
                    Some("line") if voiced && e[4].as_str() != Some("opp") => (None, 0.0),
                    Some("line") => {
                        let who = if e[4].as_str() == Some("opp") { 1 - k } else { k };
                        let line = (self.data[who].lines.get(&e[2].to_string())).and_then(|b| b.get(e[3].as_u64().unwrap_or(u64::MAX) as usize).cloned().flatten());
                        line.map_or((None, 0.0), |(f, v)| (Some(f), v))
                    }
                    _ => (None, 0.0),
                };
                if let Some(f) = file {
                    let voice = (e[1].as_str() == Some("line")).then(|| 41 + if e[4].as_str() == Some("opp") { 1 - k } else { k } as u8);
                    self.sounds.push(Sound { file: self.root.join(f), volume, speed: 1.0, voice, loop_at: None });
                }
            }
        }
    }

    /// Each side's hit this frame (attacker `k`'s on the other: its damage, guarded) by its sound list (0x226318): a
    /// K.O. SE 0x10 by a hand, else 0x13, instead of the list; kinds 1 / 7 guarded SE 0x16, the generic 0x7000,
    /// 0x700C, 0x700D, 0x700F by the damage (+0x152: by a hand gp-0x5BD8.. 0xC or 0x26 under 13, 0xD under 23, 0xE
    /// to 32, 0x10 above; else 0xF, 0x12, 0x11, 0x13), the others as written. A hand: the attack's end bone (+0x2C)
    /// 0 in table 0x2C16C8 (0x2009F0).
    /// shortcut: +0xEF4 / +0xEFC's cases (gp-0x5C08, -0x5C00, -0x5BF8..) are left out.
    fn hit_sounds(&mut self, hits: [Option<(u32, bool)>; 2]) {
        for (k, hit) in hits.into_iter().enumerate() {
            let Some((damage, guarded)) = hit else { continue };
            let mv = self.fight.p[k].mv;
            let hand = self.list(k).hand(mv);
            if self.fight.p[1 - k].health <= 0 && !guarded {
                self.se_id(if hand { 0x10 } else { 0x13 });
                continue;
            }
            for v in self.list(k).sound_list(mv).to_vec() {
                let id = match (v >> 12, v & 0xFFF) {
                    (1 | 7, _) if guarded => 0x16,
                    (1 | 7, 0 | 0xC | 0xD | 0xF) if hand => match damage {
                        0..13 => [0xC, 0x26][(self.random() >> 7 & 1) as usize],
                        13..23 => 0xD,
                        23..33 => 0xE,
                        _ => 0x10,
                    },
                    (1 | 7, 0 | 0xC | 0xD | 0xF) => match damage {
                        0..13 => 0xF,
                        13..23 => 0x12,
                        23..33 => 0x11,
                        _ => 0x13,
                    },
                    (1 | 7, id) => id,
                    _ => continue,
                };
                self.se_id(id);
            }
        }
    }

    /// The global SE `id` (`t4/sound/se.json`).
    fn se_id(&mut self, id: u16) {
        if let Some((f, volume)) = self.se.get(&id) {
            self.sounds.push(Sound { file: self.root.join(f), volume: *volume, speed: 1.0, voice: None, loop_at: None });
        }
    }

    /// Original command lists use weighted entries, selected by rand's low byte.
    fn random_voice(&mut self, k: usize, kind: usize) {
        let pick = (self.random() & 255) as usize;
        let Some(choices) = &self.data[k].random_lines else { return };
        let list = match kind {
            0 => &choices.attack,
            1 => &choices.hurt_light,
            _ => &choices.hurt_heavy,
        };
        if let Some(&code) = list.get(pick * list.len() / 256) {
            let cooldown = choices.cooldown;
            self.line(k, code >> 12, code & 4095);
            if kind == 0 {
                self.voice_wait[k] = cooldown;
            }
        }
    }

    fn damage_voice(&mut self, k: usize, damage: u32) {
        if self.fight.p[k].health <= 0 {
            let count = self.data[k].lines.get("4").map_or(0, Vec::len);
            if count != 0 {
                let i = (self.random() & 255) as usize * count / 256;
                self.line(k, 4, i as u16);
            }
        } else if self.random() & 3 != 0 {
            self.random_voice(k, if damage < 20 { 1 } else { 2 });
        }
    }

    /// Side `k`'s line `i` of bank `bank` (its `lines`).
    fn line(&mut self, k: usize, bank: u16, i: u16) {
        let line = self.data[k].lines.get(&bank.to_string()).and_then(|b| b.get(usize::from(i)).cloned().flatten());
        if let Some((f, volume)) = line {
            self.sounds.push(Sound { file: self.root.join(f), volume, speed: 1.0, voice: Some(41 + k as u8), loop_at: None });
        }
    }

    /// The next of the round's deterministic picks (0x2A3178's rand: 15 bits).
    fn random(&mut self) -> u32 {
        self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        self.seed >> 16 & 0x7FFF
    }

    /// The announcer's line `n` (IOP voice bank 1).
    fn say(&mut self, n: u64) {
        if let Some(f) = self.ui["voices"]["iop"][n as usize].as_str() {
            self.sounds.push(Sound { file: self.root.join(f), volume: 1.0, speed: 1.0, voice: Some(ANNOUNCER), loop_at: None });
        }
    }

    /// The fight UI's sound effect `id`.
    fn se(&mut self, id: u64) {
        let e = &self.ui["voices"]["se"][format!("{id:#x}")];
        if let Some(f) = e["file"].as_str() {
            self.sounds.push(Sound { file: self.root.join(f), volume: e["volume"].as_f64().unwrap_or(1.0) as f32, speed: 1.0, voice: None, loop_at: None });
        }
    }

    /// Banner `key` of the fight UI showing `text` (its palette and top unless given).
    fn banner(&mut self, key: &str, text: String, palette: Option<u64>, y: Option<f64>) {
        let b = &self.ui["banners"][key];
        self.banners.push(Banner {
            text,
            palette: palette.or(b["palette"].as_u64()).unwrap_or(0) as usize,
            kind: b["type"].as_u64().unwrap_or(3) as u32,
            x: b["x"].as_f64().map(|x| x as f32),
            y: y.or(b["y"].as_f64()).unwrap_or(194.0) as f32,
            s0: b["s0"].as_f64().unwrap_or(1.0) as f32,
            hold: b["hold"].as_u64().unwrap_or(30) as u32,
            age: 0,
        });
    }

    /// Side `k`'s round move of outcome `key` (intro, round_win, win, lose): one of its chains by their odds, its first
    /// move (the move list goes on to the rest).
    fn play(&mut self, k: usize, key: &str) {
        if self.is_extra(k) {
            return self.play_extra(k, key);
        }
        let r = self.random() as f64 / 32768.0;
        let Some(outcomes) = self.data[k].rounds[key].as_array() else { return };
        let mut sum = 0.0;
        let pick = outcomes.iter().find(|o| {
            sum += o["p"].as_f64().unwrap_or(0.0);
            r < sum
        });
        let Some(first) = pick.or(outcomes.last()).map(|o| &o["chain"][0]) else { return };
        let Some(m) = first["move"].as_u64() else { return };
        // (its camera, if it has one: an intro's, a win pose's)
        if let Some(c) = first["camera"].as_u64() {
            self.shot = Some((k, c as usize, Vec3::ZERO, 0, 0));
        }
        let mut fight = std::mem::take(&mut self.fight);
        {
            let this = &*self;
            fight.p[k].play(&this.lists[k], m as u32);
        }
        self.fight = fight;
        if self.shot.is_some_and(|s| s.0 == k) {
            self.place_shot();
        }
    }

    /// The round's flow (0x1BC888 by the fight UI's `timeline`): the intros, the start's line and banners, the clock,
    /// a K.O. or time up and its line and banner, the replay, the result, the next round or the match's end.
    fn step_round(&mut self) {
        let timeline = self.ui["timeline"].clone();
        let t = |k: &str| timeline[k].as_u64().unwrap_or(0) as u32;
        let health = [0, 1].map(|k| self.fight.p[k].health);
        self.phase = match self.phase {
            // each intro alone at the arena's middle, the other side far off, till it is back in its stance
            Phase::Intro(k, 0) => {
                self.fight = self.start_fight();
                self.shot = None;
                self.play(k, "intro");
                let mid = [self.centre[0], self.centre[1]];
                for (j, p) in self.fight.p.iter_mut().enumerate() {
                    let (h, off) = (p.hips, if j == k { 0.0 } else { 50_000.0 });
                    p.shift([mid[0] - h[0] + off, mid[1] - h[2]]);
                }
                if self.extra.iter().any(Option::is_some) {
                    self.seat_extras();
                    if self.is_extra(k) {
                        self.play(k, "intro");
                    }
                }
                self.place_shot();
                Phase::Intro(k, 1)
            }
            Phase::Intro(k, n) if n < 900 && (n < 2 || if self.is_extra(k) { self.extra_busy(k) } else { self.fight.p[k].mv != self.lists[k].stance() }) => Phase::Intro(k, n + 1),
            Phase::Intro(0, _) => Phase::Intro(1, 0),
            Phase::Intro(..) => {
                self.fight = self.start_fight();
                self.seat_extras();
                Phase::Start(0)
            }
            Phase::Start(n) => {
                let last = 2 * self.rounds_to_win - 1;
                // (each round's READY? opens on a shot drawn by rand(), 0x21FE90 case 4 at scene state 4: PCSX2 t4eng31)
                if n == 0 {
                    let draw = Some(self.fight.rand.rand());
                    self.result_cam = kumite_sim::t4::ResultCamera::ready(draw, &mut self.ko_shot, &self.fight, [&*self.lists[0], &*self.lists[1]], self.stage, self.area);
                }
                if n == t("round_voice") {
                    let v = if self.round == last { self.ui["voices"]["final_round"].as_u64() } else { self.ui["voices"]["round_base"].as_u64().map(|b| b + u64::from(self.round) - 1) };
                    v.into_iter().for_each(|v| self.say(v));
                }
                if n == t("round_banner") {
                    if self.round == last {
                        self.banner("final_round", "FINAL ROUND".into(), None, None);
                    } else {
                        self.banner("round", format!("ROUND {}", self.round), None, None);
                    }
                    self.banner("ready", "READY?".into(), None, None);
                }
                if n == t("fight_banner") {
                    self.banner("fight", "FIGHT!".into(), None, None);
                }
                if n == t("fight_voice") {
                    self.se(0xCA);
                }
                if n + 1 >= t("control") {
                    Phase::Fight
                } else {
                    Phase::Start(n + 1)
                }
            }
            Phase::Fight => {
                self.clock = self.clock.saturating_sub(1);
                // the K.O. table 0x30B998: 0 K.O., 1 TIME UP, 2 DOUBLE K.O., 3 PERFECT (the winner untouched)
                // shortcut: GREAT (4) is never picked: its rule is not traced
                let ko = |w: usize| if health[w] >= self.max_health { 3 } else { 0 };
                match (health[0] <= 0, health[1] <= 0) {
                    (true, true) => Phase::Over(None, 2, 0),
                    (false, true) => Phase::Over(Some(0), ko(0), 0),
                    (true, false) => Phase::Over(Some(1), ko(1), 0),
                    // time up: the one with more health
                    _ if self.clock == 0 => Phase::Over((health[0] != health[1]).then_some(usize::from(health[1] > health[0])), 1, 0),
                    _ => Phase::Fight,
                }
            }
            Phase::Over(w, ko, n) => {
                let e = self.ui["ko_table"][ko].clone();
                if n == 0 {
                    if let Some(w) = w {
                        self.wins[w] += 1;
                    }
                    self.ended = health;
                    log::info!("Tekken 4 round {} over: winner {w:?}, health {health:?}, {} s left", self.round, self.clock / 60);

                    e["voice"].as_u64().into_iter().for_each(|v| self.say(v));
                    e["se"].as_u64().into_iter().for_each(|v| self.se(v));
                }
                if n == t("ko_banner") {
                    self.banner("ko", e["text"].as_str().unwrap_or("K.O.").into(), e["palette"].as_u64(), None);
                }
                match n + 1 >= t("replay") {
                    // (a time up has none)
                    true if ko != 1 && !self.history.is_empty() => {
                        self.replay_banner();
                        self.replay_cam = kumite_sim::t4::ReplayCamera::new(&self.fight, [&*self.lists[0], &*self.lists[1]], w, self.stage);
                        Phase::Replay(w, 0)
                    }
                    true => Phase::Result(w, 0),
                    false => Phase::Over(w, ko, n + 1),
                }
            }
            Phase::Replay(w, n) if (n as usize + 1) < 2 * self.history.len() => Phase::Replay(w, n + 1),
            Phase::Replay(w, _) => Phase::Result(w, 0),
            Phase::Result(w, n) => {
                let won = w.filter(|&w| self.wins[w] >= self.rounds_to_win);
                if n == 0 {
                    // both back in the stance where the next round starts, then each to its round move by the round's
                    // dispatcher (shortcut 0: PCSX2 traced both entering it on the result's first frame, the loser too:
                    // its lose move from the floor, Kazuya and Paul, rounds and match)
                    self.history.clear();
                    self.shot = None;
                    // (on the round's start spots again, where the next round starts: PCSX2 VS t4eng7 match3, both
                    // rounds' results put the roots back on the area's record, the loser's from where it lay)
                    self.fight = self.start_fight();
                    self.seat_extras();
                    if let Some(w) = w {
                        self.play(w, if won.is_some() { "win" } else { "round_win" });
                        self.play(1 - w, if won.is_some() { "lose" } else { "round_lose" });
                    }
                    // (0x1BD6xx: the match going on case 6, won 7 (0x1BD120), SURVIVAL's won fight too: PCSX2 t4eng31 sv1, shot 6,
                    // then the win pose's own camera)
                    let case = if won.is_some() { 7 } else { 6 };
                    self.result_cam = kumite_sim::t4::ResultCamera::pick(case, &self.fight, [&*self.lists[0], &*self.lists[1]], self.stage, self.area, self.solo.then_some(0), w);
                }
                // (the winner's roster row: its short name, name voice, the frames to the "wins" sound)
                // (a TTT fighter's: its own name, no name voice)
                let r = w.filter(|&w| !self.is_extra(w)).and_then(|w| self.lists[w].roster).map(|r| self.ui["roster"][r].clone()).unwrap_or_default();
                let short = w.and_then(|w| self.extra[w].as_ref()).map_or_else(|| r["short"].as_str().unwrap_or("").to_string(), |x| x.name.clone());
                if n == t("result_text") {
                    // (0x1BBAB8: both +0x90 = -1 DRAW, SE 0xD2; one player against the CPU (0x2A9878 +0x27) YOU WIN / YOU
                    // LOSE by the player's side +0x29, SE 0xC6 / 0xC7, no name: PCSX2 story, t4eng11 and t4eng15's arc)
                    let res = self.ui["banners"]["result"].clone();
                    let line = match w {
                        Some(0) if self.solo => Some(("YOU WIN", res["palette_win"].as_u64(), 0xC6)),
                        Some(_) if self.solo => Some(("YOU LOSE", res["palette_lose"].as_u64(), 0xC7)),
                        None => Some(("DRAW", res["palette_draw"].as_u64(), 0xD2)),
                        Some(_) => None,
                    };
                    match line {
                        Some((text, pal, se)) => {
                            self.banner("result", text.into(), pal, None);
                            self.se(se);
                        }
                        None => {
                            r["voice"].as_u64().into_iter().for_each(|v| self.say(v));
                            let (y, pal) = (self.ui["banners"]["wins"]["y"].clone(), res["palette_win"].as_u64());
                            self.banner("wins", short, pal, y[0].as_f64());
                            self.banner("wins", "WINS".into(), pal, y[1].as_f64());
                        }
                    }
                }
                if w.is_some() && !self.solo && n == t("result_text") + r["wins_delay"].as_u64().unwrap_or(0) as u32 {
                    self.se(0xC8);
                }
                match (n + 1 >= t("round_end"), won) {
                    (false, _) => Phase::Result(w, n + 1),
                    (true, Some(w)) => Phase::Won(w),
                    (true, None) => {
                        self.round += 1;
                        self.clock = self.round_frames;
                        self.fight = self.start_fight();
                        self.seat_extras();
                        Phase::Start(0)
                    }
                }
            }
            Phase::Won(k) => Phase::Won(k),
        };
    }

    /// The replay's camera ([`kumite_sim::t4::ReplayCamera`]) and the fight camera's rise over the floor's 0x2000 bands
    /// (0x2188E4: one up a frame both stand over one, one down otherwise; the camera itself is the fight's,
    /// [`Fight::camera`]).
    fn step_camera(&mut self) {
        if matches!(self.phase, Phase::Replay(..)) {
            let mut cam = std::mem::take(&mut self.replay_cam);
            cam.step(self.shown(), [&*self.lists[0], &*self.lists[1]], self.fight_camera_floor());
            self.replay_cam = cam;
        }
        if matches!(self.phase, Phase::Start(_) | Phase::Result(..) | Phase::Won(_))
            && let Some(mut cam) = self.result_cam.take()
        {
            cam.step(&self.fight, [&*self.lists[0], &*self.lists[1]], self.stage, self.fight_camera_floor());
            self.result_cam = (!cam.over).then_some(cam);
        }
        if let Some(fl) = self.floor.as_ref().filter(|f| !f.rise.is_empty()) {
            let over = (0..2).all(|k| fl.over_rise(Vec3::new(self.fight.p[k].root[0], 0.0, self.fight.p[k].root[1])));
            self.rise = if over { (self.rise + 1).min(60) } else { self.rise.saturating_sub(1) };
        }
    }

    /// The camera's eye and aim (m): the fight camera's ([`Fight::camera`]) over the lower floor under the two; risen
    /// by r = rise / 60: the eye 1.2 r m up, the aim 9 r mm down, the eye put back at its distance (0x218B8C).
    pub fn camera(&self) -> (Vec3, Vec3, Option<f32>) {
        if let Some(b) = &self.brawl {
            return self.brawl_camera(b);
        }
        self.duel_camera()
    }

    fn duel_camera(&self) -> (Vec3, Vec3, Option<f32>) {
        if let Some(f) = &self.force {
            return self.force_view(f);
        }
        let floor = [0, 1].map(|k| self.floor_y(k) / tekken::UNITS);
        let r = f32::from(self.rise) / 60.0;
        let ground = floor[0].min(floor[1]);
        let (place, at) = self.shown().camera();
        let (place, at) = (Vec3::from(place) / tekken::UNITS + Vec3::Y * ground, Vec3::from(at) / tekken::UNITS + Vec3::Y * ground);
        let dist = place.distance(at);
        let aim = at - Vec3::Y * 0.009 * r;
        let eye = place + Vec3::Y * 1.2 * r;
        if let Some((mut e, t, fov)) = self.shot_view().filter(|_| !self.show_loser && matches!(self.phase, Phase::Intro(..) | Phase::Result(Some(_), _) | Phase::Won(_))) {
            e.y = e.y.max(self.camera_floor(e) + 0.2);
            return (e, t, Some(fov));
        }
        let with = |(e, t): (Vec3, Vec3)| (e, t, None);
        // (the result camera over the fight's by its share, 0x2191C8 -> 0x21E320: the eye put at the eased distance)
        if let Some((p, a, share)) = self.result_cam.as_ref().filter(|_| !self.show_loser && matches!(self.phase, Phase::Start(_) | Phase::Result(..) | Phase::Won(_))).map(|c| c.view()) {
            let up = |v: [f32; 3]| Vec3::from(v) / tekken::UNITS + Vec3::Y * ground;
            let (p, a) = (up(p), up(a));
            let (e, t) = (eye.lerp(p, share), aim.lerp(a, share));
            let d = eye.distance(aim) * (1.0 - share) + p.distance(a) * share;
            return (t + (e - t).normalize_or_zero() * d, t, None);
        }
        match self.phase {
            // (a round's result looks at the loser getting up from behind it, the winner beyond: PCSX2 ref_vs 4:47)
            Phase::Result(Some(k), _) if self.wins[k] < self.rounds_to_win => with(self.behind(1 - k)),
            Phase::Intro(k, n) | Phase::Result(Some(k), n) => with(self.front(k, n)),
            Phase::Won(k) if self.show_loser => with(self.front(1 - k, 255)),
            Phase::Won(k) => with(self.front(k, 255)),
            // (the replay's own camera, its field of view 37 degrees across the 4:3 picture to the fight's 50)
            Phase::Replay(..) => self.replay_view(ground),
            // (an event camera's own field of view against the fight's 50 degrees across)
            _ => {
                let fov = self.shown().view().2;
                let half = |deg: f32| (deg.to_radians() / 2.0).tan();
                let fov = (fov != kumite_sim::t4::FIGHT_FOV).then(|| 2.0 * (224.0 / 640.4927 * half(fov) / half(kumite_sim::t4::FIGHT_FOV)).atan());
                let eye = aim + (eye - aim).normalize_or_zero() * dist;
                let eye = if self.shown().needs_camera_clearance() { self.clear_eye(eye, aim) } else { eye };
                (eye, aim, fov)
            }
        }
    }

    /// The round move's camera stands where its fighter stands now.
    fn place_shot(&mut self) {
        let Some((k, ..)) = self.shot else { return };
        let (p, y) = (&self.fight.p[k], self.floor_y(k));
        if let Some(s) = self.shot.as_mut() {
            (s.2, s.3) = (Vec3::new(p.root[0], y, p.root[1]) / tekken::UNITS, p.facing);
        }
    }

    /// The round move's camera a frame on, its height eased 0.08 a frame toward its fighter's floor (0x21BDF8: +0x44 =
    /// 0.92 of itself + 0.08 of the root's y + the floor under it, 0x21E190).
    /// shortcut: game mode 10 (0x2A9878, not identified) takes that height at once; upgrade when it is known.
    fn step_shot(&mut self) {
        let Some(k) = self.shot.map(|s| s.0) else { return };
        let y = self.floor_y(k) / tekken::UNITS;
        if let Some(s) = self.shot.as_mut() {
            s.2.y = s.2.y * 0.92 + y * 0.08;
            s.4 += 1;
        }
    }

    /// The round move's camera this frame (its last key held after its end): eye, target (m) and vertical fov
    /// (radians), the keys put at the fighter's root turned by its facing (the game's +x forward, +z its left: a move's
    /// camera command, 0x1C15A8, runs slot mode 8 0x21BDF8 whatever the side; PCSX2: Christie's ARCADE intro as P2 within
    /// 17 mm across the floor, +z right 123-910 mm off, job t4force3 #15).
    pub fn shot_view(&self) -> Option<(Vec3, Vec3, f32)> {
        let (k, c, at, facing, n) = self.shot?;
        let keys = self.data[k].cameras["cameras"][c]["keys"].as_array()?;
        let key = keys.get((n as usize).min(keys.len().checked_sub(1)?))?;
        let v = |i: usize| key[i].as_f64().unwrap_or(0.0) as f32;
        let a = f32::from(facing) * std::f32::consts::TAU / 65536.0;
        let (fwd, left) = (Vec3::new(a.sin(), 0.0, a.cos()), Vec3::new(-a.cos(), 0.0, a.sin()));
        let place = |x: f32, y: f32, z: f32| at + fwd * x + Vec3::Y * y + left * z;
        Some((place(v(0), v(1), v(2)), place(v(3), v(4), v(5)), v(7).to_radians()))
    }

    /// A camera behind side `k`'s fighter (by its facing), aimed past its hips (following them as it gets up).
    /// shortcut: placed by eye on PCSX2's stills; upgrade with Tekken 4's result camera.
    fn behind(&self, k: usize) -> (Vec3, Vec3) {
        let p = &self.fight.p[k];
        let a = f32::from(p.facing) * std::f32::consts::TAU / 65536.0;
        let (fwd, y) = (Vec3::new(a.sin(), 0.0, a.cos()), self.floor_y(k) / tekken::UNITS);
        let at = Vec3::new(p.hips[0], 0.0, p.hips[2]) / tekken::UNITS + Vec3::Y * y;
        (at - fwd * 3.2 + Vec3::Y * 1.2, at + fwd * 0.8 + Vec3::Y * 0.6)
    }

    /// A camera before side `k`'s fighter, `n` frames on (turning slowly about it).
    fn front(&self, k: usize, n: u32) -> (Vec3, Vec3) {
        let h = self.hips()[k];
        // (well off its front, on the side away from its opponent, who stands before it)
        let aim = Vec3::new(h.x, self.floor_y(k) / tekken::UNITS + 1.1, h.z);
        let eye = |off: f32| {
            let a = f32::from(self.fight.p[k].facing) * std::f32::consts::TAU / 65536.0 + off - n as f32 * 0.003 * off.signum();
            aim + Vec3::new(a.sin(), 0.08, a.cos()) * 3.0
        };
        let other = self.hips()[1 - k];
        let (a, b) = (eye(1.3), eye(-1.3));
        (if a.distance(other) >= b.distance(other) { a } else { b }, aim)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)] // tests: a failure stops them
mod tests {
    use super::*;
    use kumite_sim::t4::HEALTH;

    fn pack() -> Option<std::path::PathBuf> {
        let p = std::env::var_os("OK_T4_PACK");
        if p.is_none() {
            eprintln!("skipped: OK_T4_PACK unset");
        }
        p.map(|p| Path::new(&p).join("assets"))
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: Steve's stance as the rules pose it (their own bones from the glb's local turns
    /// and the pack's tracks) stands where the glb's pose puts his hips (its roots' tracks scaled by his 105 %): 0.9-1.1
    /// m up.
    #[test]
    fn steves_bones_stand() {
        let Some(root) = pack() else { return };
        let f = T4Fight::load(&root, [16, 0], [1, 1], None, Arc::default()).unwrap();
        let l = [&*f.lists[0], &*f.lists[1]];
        let mut fight = Fight::new(l, [0.0; 2], 0, 900.0, true);
        // (past the blend the first pose starts: 4 frames from nothing, as the converter's row player)
        for _ in 0..8 {
            fight.step(l, [0, 0]);
        }
        let p = &fight.p[0];
        assert_eq!(p.mv, f.lists[0].stance());
        let pose = f.node_pose(0, f.lists[0].motion_of(p.mv), p.frame - 1);
        let glb = pose[f.bones[0][0]].w_axis.truncate() * f.scale(0) + Vec3::new(p.root[0], 0.0, p.root[1]);
        let hips = Vec3::from(p.hips);
        eprintln!("stance hips: rules {hips} glb {glb}");
        assert!((800.0..1200.0).contains(&hips.y), "hips {hips}");
        assert!(hips.distance(glb) < 1.0, "rules {hips} vs glb {glb}");
    }

    /// `OK_T4_PACK=… OK_T4_CAM15=<PCSX2 log, job t4force3 #15>`: Christie's ARCADE intro as P2 on the Jungle (slot mode
    /// 8, her move 983's camera 0) played by ours at her logged root and facing, the camera as drawn: the eye and look-at
    /// within 5 mm of the PS2's on 9 frames in 10 (median 0.2; the log's reads across a cut are off). The PS2's first 36
    /// frames hold the eye on Jungle's camera floor (0x21DA58) and the keys' height eases to her floor.
    #[test]
    fn intro_as_ps2() {
        let (Some(root), Some(log)) = (pack(), std::env::var_os("OK_T4_CAM15")) else { return };
        let st = kumite_assets::Stage::load(&root.join("t4/stage_03.glb")).unwrap();
        let mm = |t: &[[Vec3; 3]]| t.iter().map(|t| t.map(|v| v * tekken::UNITS)).collect();
        let floor = kumite_sim::Floor { triangles: mm(&st.floor), rise: mm(&st.t4_rise), wet: mm(&st.t4_wet), water: mm(&st.t4_water), cam: mm(&st.t4_cam) };
        let mut f = T4Fight::load(&root, [8, 8], [1, 1], Some(Arc::new(floor)), Arc::default()).unwrap();
        f.set_stage(3);
        f.place = st.t4_place;
        // ([4] slot mode, [6] its frame (one on from the keys drawn), [8..14] eye / look-at, [21..25] P2's root x, y, z,
        // facing; PCSX2's place, mm)
        let rows: Vec<Vec<f64>> = std::fs::read_to_string(log).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let rows: Vec<&Vec<f64>> = rows.iter().filter(|r| r[4] == 8.0).collect();
        let place = st.t4_place;
        let ours = |r: &[f64], i: usize| place.transform_point3(Vec3::new(r[i] as f32, r[i + 1] as f32, r[i + 2] as f32) / tekken::UNITS);
        let (at, a) = (ours(rows[0], 21), rows[0][24] as f32 * std::f32::consts::TAU / 65536.0);
        let fwd = place.transform_vector3(Vec3::new(a.sin(), 0.0, a.cos()));
        f.fight = f.start_fight();
        f.fight.p[1].play(&f.lists[1], 983);
        // (her facing turned to the logged one, her hips with it about her root: the camera's height starts on their floor)
        let p = &mut f.fight.p[1];
        let facing = (fwd.x.atan2(fwd.z) * 65536.0 / std::f32::consts::TAU) as i32 as u16;
        let (s, c) = (f32::from(facing.wrapping_sub(p.facing)) * std::f32::consts::TAU / 65536.0).sin_cos();
        let (x, z) = (p.hips[0] - p.root[0], p.hips[2] - p.root[1]);
        (p.facing, p.hips[0], p.hips[2]) = (facing, p.root[0] + x * c + z * s, p.root[1] + z * c - x * s);
        for (k, p) in f.fight.p.iter_mut().enumerate() {
            p.shift([at.x * tekken::UNITS - p.root[0] + if k == 0 { 50_000.0 } else { 0.0 }, at.z * tekken::UNITS - p.root[1]]);
        }
        (f.shot, f.phase) = (Some((1, 0, Vec3::ZERO, 0, 0)), Phase::Intro(1, 1));
        f.place_shot();
        let mut off = vec![];
        for n in 1..150 {
            let (eye, look, _) = f.camera();
            for r in rows.iter().filter(|r| r[6] == f64::from(n)) {
                off.push(eye.distance(ours(r, 8)).max(look.distance(ours(r, 11))) * tekken::UNITS);
            }
            f.step([Pad::default(); 2]);
        }
        off.sort_by(f32::total_cmp);
        assert!(off.len() > 100 && off[off.len() * 9 / 10] < 5.0, "{} frames, median {:?}, 90th {:?}", off.len(), off.get(off.len() / 2), off.get(off.len() * 9 / 10));
    }

    /// `OK_T4_PACK=… OK_T4_CAM15=<PCSX2 log, job t4force3 #15>`: round 1's READY? shot on the Jungle after Christie's
    /// intro (slot mode 7, shot 0: 8 m off behind P2, its key 800 up) with Xiaoyu and Christie on their logged spots, the
    /// camera as drawn (0x2191C8: the shot over the fight camera by its share, the distance eased). While the shot holds
    /// at least half the picture (its first 20 frames; the log's slot frame one on from the shot drawn) the eye stays on
    /// Jungle's camera floor + 200 (0x21E6E8 -> 0x21DA58): within 30 mm of the PS2's height (the keys alone: ~200 under),
    /// 100 mm overall (P2's body turn ~0.6 degree off at 8 m), the look-at within 20 mm. Later frames follow ours'
    /// fight camera, ~370 mm off the PS2's here (restarted on the spots, not carried from the intro).
    #[test]
    fn round_start_shot_as_ps2() {
        let (Some(root), Some(log)) = (pack(), std::env::var_os("OK_T4_CAM15")) else { return };
        let st = kumite_assets::Stage::load(&root.join("t4/stage_03.glb")).unwrap();
        let mm = |t: &[[Vec3; 3]]| t.iter().map(|t| t.map(|v| v * tekken::UNITS)).collect();
        let floor = kumite_sim::Floor { triangles: mm(&st.floor), rise: mm(&st.t4_rise), wet: mm(&st.t4_wet), water: mm(&st.t4_water), cam: mm(&st.t4_cam) };
        let mut f = T4Fight::load(&root, [7, 8], [1, 1], Some(Arc::new(floor)), Arc::default()).unwrap();
        f.set_stage(3);
        f.place = st.t4_place;
        // ([4] slot mode, [5] shot, [6] its frame, [7] of, [8..14] eye / look-at as drawn, [14] / [21] P1's / P2's root;
        // PCSX2's place, mm)
        let rows: Vec<Vec<f64>> = std::fs::read_to_string(log).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let rows: Vec<&Vec<f64>> = rows.iter().filter(|r| r[4] == 7.0 && r[5] == 0.0 && r[7] == 60.0).collect();
        let place = st.t4_place;
        let ours = |r: &[f64], i: usize| place.transform_point3(Vec3::new(r[i] as f32, r[i + 1] as f32, r[i + 2] as f32) / tekken::UNITS);
        let (a, b) = (ours(rows[0], 14) * tekken::UNITS, ours(rows[0], 21) * tekken::UNITS);
        f.set_area([a.x, a.z, b.x, b.z]);
        f.phase = Phase::Start(1);
        f.result_cam = kumite_sim::t4::ResultCamera::ready(None, &mut 0, &f.fight, [&*f.lists[0], &*f.lists[1]], 3, f.area);
        let mut off = vec![];
        for n in 0..20 {
            f.step([Pad::default(); 2]);
            let (eye, look, _) = f.camera();
            // (slot frame 1 still reads the fight camera: the cut)
            for r in rows.iter().filter(|r| n > 0 && r[6] == f64::from(n + 1)) {
                let (e, l) = (ours(r, 8), ours(r, 11));
                off.push([eye.distance(e), (eye.y - e.y).abs(), look.distance(l)].map(|v| v * tekken::UNITS));
            }
        }
        let max = |i: usize| off.iter().map(|o| o[i]).fold(0.0, f32::max);
        assert!(off.len() >= 14 && max(0) < 100.0 && max(1) < 30.0 && max(2) < 20.0, "{} frames, eye {} (height {}), look-at {} mm", off.len(), max(0), max(1), max(2));
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: every fighter's COMMAND LIST rows, their demonstrations played against a copy of
    /// the fighter 900 mm off (practice's dummy and camera, no K.O.: the converter's row player, the pack's `moves`; a
    /// frame without a pad after the last), enter the same moves, every row.
    #[test]
    fn rows_play_as_the_converter_plays_them() {
        let Some(root) = pack() else { return };
        for id in 0..18 {
            let f = T4Fight::load(&root, [id, id], [1, 1], None, Arc::default()).unwrap();
            let l = &*f.lists[0];
            let mut wrong = vec![];
            for (i, row) in l.rows.iter().enumerate() {
                let mut fight = Fight::new([l, l], [0.0; 2], 0, 900.0, false);
                let mut moves = vec![];
                fight.dummy = true;
                fight.practice_camera();
                // (practice: Yoshimitsu's Double Suicide does not K.O. him)
                fight.p.iter_mut().for_each(|p| p.health = i32::MAX / 2);
                // (as the converter's row player: the first pad walked before the first frame)
                fight.walks([l, l], [row.demo.first().copied().unwrap_or(0), 0]);
                for k in 1..=row.demo.len() {
                    let before = fight.p[0].mv;
                    fight.step([l, l], [row.demo.get(k).copied().unwrap_or(0), 0]);
                    if fight.p[0].mv != before && fight.p[0].mv != l.stance() {
                        moves.push(fight.p[0].mv);
                    }
                }
                if moves != row.moves {
                    wrong.push(format!("row {i} {}: {moves:?} vs {:?}", row.name, row.moves));
                }
            }
            assert!(wrong.is_empty(), "{}: {wrong:#?}", l.name);
        }
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: the rows of every drill TRAINING plays (0x1D4200: drill 0, Violet's drill 1 in her
    /// costumes 1 / 2), each its demonstration played alone as practice's, are named by the move patterns (0x1B26B0,
    /// +0x2D4) on some frame, every fighter; but for the rows a demonstration alone cannot do: Law's Dragon Knuckle
    /// Combo (in the Dragon Charge the drill's row before leaves), King's Blind Kick (turned round), Kazuya's Rising
    /// Uppercut and Spinning Demon (the row player enters no move from the crouch dash).
    #[test]
    fn drill_rows_are_recognised_from_their_demonstrations() {
        let Some(root) = pack() else { return };
        let mut wrong = vec![];
        let mut rows = 0;
        for id in 0..18 {
            let f = T4Fight::load(&root, [id, id], [1, 1], None, Arc::default()).unwrap();
            let l = &*f.lists[0];
            let t = &l.training;
            const ALONE: [(u16, u16); 4] = [(1, 43), (3, 46), (14, 63), (14, 64)];
            let played = if l.character == 15 { 2 } else { 1 };
            for (d, &[start, _]) in t.drills.iter().enumerate().take(played) {
                for k in usize::from(start).. {
                    let i = t.at(k);
                    if i == 0 {
                        break;
                    }
                    if ALONE.contains(&(l.character, i)) {
                        continue;
                    }
                    let row = &l.rows[usize::from(i)];
                    let mut fight = Fight::new([l, l], [0.0; 2], 0, 900.0, false);
                    fight.dummy = true;
                    fight.practice_camera();
                    fight.p.iter_mut().for_each(|p| p.health = i32::MAX / 2);
                    fight.p[0].costume = if l.character == 15 && d == 0 { 2 } else { 0 };
                    fight.walks([l, l], [row.demo.first().copied().unwrap_or(0), 0]);
                    let mut seen = false;
                    for k in 1..=row.demo.len() + 60 {
                        fight.step([l, l], [row.demo.get(k).copied().unwrap_or(0), 0]);
                        seen |= fight.p[0].row == i as i16;
                    }
                    rows += 1;
                    if !seen {
                        wrong.push(format!("{} drill {d} row {i} {} ({}): {}", l.name, row.name, row.command, fight.p[0].row));
                    }
                }
            }
        }
        eprintln!("{} of {rows} drill rows not recognised", wrong.len());
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: TRAINING with Paul: past the intros and the round's start, his drill's rows done
    /// one by one by their demonstrations (60 frames between) count up its row (0x1D4318) and end it with its time.
    #[test]
    fn pauls_drill_is_done_by_its_rows() {
        let Some(root) = pack() else { return };
        let mut f = T4Fight::load(&root, [0, 0], [1, 2], None, Arc::default()).unwrap();
        f.training();
        // (no drill: practice without a round, which never reaches the fight)
        let Some(d) = f.drill.clone() else { return eprintln!("skipped: the pack has no TRAINING drills (format < 16)") };
        // (the intros, 900 frames a side at most, and the round's start)
        let started = (0..2000).any(|_| {
            f.step([Pad::default(); 2]);
            matches!(f.phase, Phase::Fight)
        });
        assert!(started, "TRAINING never reached the fight: {:?}", f.phase);
        let t = f.lists[0].training.clone();
        let rows: Vec<u16> = (d.start..).map(|k| t.at(k)).take_while(|&r| r != 0).collect();
        for _ in 0..DRILL_LEAD {
            f.step([Pad::default(); 2]);
        }
        let pad = |b: u16| Pad {
            right: b & 0x2000 != 0,
            left: b & 0x8000 != 0,
            up: b & 0x1000 != 0,
            down: b & 0x4000 != 0,
            buttons: [0x80, 0x10, 0x40, 0x20].iter().enumerate().fold(0, |a, (k, &m)| a | u8::from(b & m != 0) << k),
            ..Pad::default()
        };
        for (k, &r) in rows.iter().enumerate() {
            let demo = f.lists[0].rows[usize::from(r)].demo.clone();
            for b in demo.iter().copied().chain(std::iter::repeat_n(0, 60)) {
                f.step([pad(b), Pad::default()]);
            }
            assert_eq!(f.drill.as_ref().unwrap().at, d.start + k + 1, "row {k} ({r} {})", f.lists[0].rows[usize::from(r)].name);
        }
        let d = f.drill.unwrap();
        eprintln!("Paul's drill: {} rows in {:?} frames", rows.len(), d.time);
        assert!(d.time.is_some());
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: Marduk's throw in his Sample Combo 4 (row 77, camera code 0x1B) cuts to the
    /// throw's event camera as PCSX2 (t4eng17/ps/m8_marduk.json, t4eng21/ps/m77.json: mode 3 from row frame 27, its shot
    /// shown from frame 44: 4 m flat from the look-at, field of view 41-44; its end eased out from the throw's damage
    /// (frame 110 of 780) over 50 frames, then held at no share till the partner's 781 ends: 164 frames of the shot,
    /// +0x08, and mode 0 at row frame 207).
    #[test]
    fn marduks_throw_cuts_to_its_event_camera() {
        let Some(root) = pack() else { return };
        let f = T4Fight::load(&root, [17, 17], [1, 1], None, Arc::default()).unwrap();
        let l = &*f.lists[0];
        let row = &l.rows[77];
        let mut fight = Fight::new([l, l], [0.0; 2], 0, 900.0, false);
        (fight.dummy, fight.camera_events) = (true, f.camera_events.clone());
        fight.practice_camera();
        fight.walks([l, l], [row.demo.first().copied().unwrap_or(0), 0]);
        let (mut code, mut shown, mut runs) = (None, vec![], vec![]);
        for k in 1..=row.demo.len() + 200 {
            fight.step([l, l], [row.demo.get(k).copied().unwrap_or(0), 0]);
            if code.is_none() && fight.p[0].camera_code() == 0x1B {
                code = Some(k);
            }
            if fight.event_camera() {
                runs.push(k);
            }
            let (place, at, fov) = fight.view();
            if fov != kumite_sim::t4::FIGHT_FOV {
                shown.push((k, ((place[0] - at[0]).hypot(place[2] - at[2]), fov)));
            }
        }
        let (Some(code), Some(&(first, (d, fov)))) = (code, shown.first()) else { panic!("no code 0x1B or no event camera: {shown:?}") };
        eprintln!("code 0x1B at {code}, shown {first}..{:?} ({} frames), {d:.0} mm flat, fov {fov:.2}", shown.last().map(|s| s.0), shown.len());
        assert!((16..=18).contains(&(first - code)) && (3990.0..4100.0).contains(&d) && (41.0..=44.0).contains(&fov), "{shown:?}");
        // (the shot's frames from its first shown to the one that ends the slot, which PCSX2's +0x08 counts too)
        let end = runs.last().copied().unwrap_or(0) + 1;
        assert_eq!(end + 1 - first, 164, "shown {first}..{end}, {} of them with a share", shown.len());
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: an event's entry of flag 0x20 holds only over its arena's camera floor (0x21F824,
    /// list 3, flag 0x8000): Christie's Rodeo Spin (row 125, code 0xA1) drawn onto its scripted entry 4 (flags 0x72)
    /// shows entry 0's shot 15 on the Underground, which has no such floor (PCSX2 t4eng24_job/t33/christie_cam.json:
    /// rand() from the traced seed picks entry 4, the slot shows id 15); without an arena given the entry runs.
    #[test]
    fn an_entry_off_the_camera_floor_falls_back_to_the_first() {
        let Some(root) = pack() else { return };
        let stage = kumite_assets::Stage::load(&root.join("t4/stage_08.glb")).unwrap();
        let mm = |t: &[[Vec3; 3]]| t.iter().map(|t| t.map(|v| v * tekken::UNITS)).collect();
        let floor = kumite_sim::Floor { triangles: mm(&stage.floor), rise: mm(&stage.t4_rise), cam: mm(&stage.t4_cam), ..Default::default() };
        let id = |floor: Option<Arc<kumite_sim::Floor>>| {
            let mut f = T4Fight::load(&root, [8, 8], [1, 1], floor, Arc::default()).unwrap();
            f.set_stage(8);
            let l = &*f.lists[0];
            let row = &l.rows[125];
            let mut fight = Fight::new([l, l], [0.0; 2], 0, 900.0, false);
            (fight.dummy, fight.camera_events) = (true, f.camera_events.clone());
            fight.practice_camera();
            // (rand() past 60 of the entries' 90: entry 4)
            fight.rand.replay.push_back((0x7000_0000, 0));
            fight.walks([l, l], [row.demo.first().copied().unwrap_or(0), 0]);
            (1..=row.demo.len() + 60).find_map(|k| {
                fight.step([l, l], [row.demo.get(k).copied().unwrap_or(0), 0]);
                fight.event_id().map(|e| e.0)
            })
        };
        assert_eq!((id(Some(Arc::new(floor))), id(None)), (Some(15), Some(280)));
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: a chain throw's scripted camera eases in (0x219710, +0x20): King's Struggle
    /// Combination (row 116) at its count 2 runs scripted camera 103 (code 0x6B; PCSX2's picks, the scripted entries),
    /// its share (k - 1) / 60 at its frame +0x08 = k, 1 from 61, as PCSX2's (t4eng24_job/t33/king_chain2.json: 0 / 0 /
    /// 0.017 / 0.15 / 0.483 / 0.983 / 1 at 0 / 1 / 2 / 10 / 30 / 60 / 61).
    #[test]
    fn a_chain_throws_scripted_camera_eases_in() {
        let Some(root) = pack() else { return };
        let f = T4Fight::load(&root, [3, 3], [1, 1], None, Arc::default()).unwrap();
        let l = &*f.lists[0];
        let row = &l.rows[116];
        let mut fight = Fight::new([l, l], [0.0; 2], 0, 1200.0, false);
        // (PCSX2's picks, the scripted entries: its rand() is not ours here)
        let mut events = (*f.camera_events).clone();
        events.events.iter_mut().for_each(|e| e.retain(|e| e[2] >= 30));
        (fight.dummy, fight.camera_events) = (true, Arc::new(events));
        fight.practice_camera();
        fight.walks([l, l], [row.demo.first().copied().unwrap_or(0), 0]);
        let mut shares = vec![];
        for k in 1..=row.demo.len() + 200 {
            fight.step([l, l], [row.demo.get(k).copied().unwrap_or(0), 0]);
            if let Some((103, w)) = fight.event_id() {
                shares.push(w);
            }
        }
        let want: Vec<f32> = (0..63).map(|k: u16| (f32::from(k.saturating_sub(1)) / 60.0).min(1.0)).collect();
        assert!(shares.len() > 63 && shares.iter().zip(&want).all(|(a, b)| (a - b).abs() < 1e-3), "{shares:?}");
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: the replay camera (0x21B760) stands behind the winner, 40 degrees off its back
    /// (PCSX2 ARCADE t4eng15 arc/0019.png: Kazuya's back and side to the eye, Steve beyond him), at least the fight
    /// camera's 4 m from its look-at, lower than the look-at (the winner's pelvis 1 m up: 3.4 x it less 2900 down).
    #[test]
    fn the_replay_camera_stands_behind_the_winner() {
        let Some(root) = pack() else { return };
        let f = T4Fight::load(&root, [16, 0], [1, 1], None, Arc::default()).unwrap();
        let l = [&*f.lists[0], &*f.lists[1]];
        let mut fight = Fight::new(l, [0.0; 2], 0, 900.0, true);
        for _ in 0..8 {
            fight.step(l, [0, 0]);
        }
        let mut cam = kumite_sim::t4::ReplayCamera::new(&fight, l, Some(0), 0);
        cam.step(&fight, l, |_| f32::NEG_INFINITY);
        let (place, at) = cam.view();
        let (w, fwd) = (fight.p[0].hips, Vec3::new(0.0, 0.0, 1.0));
        let back = (Vec3::new(place[0] - w[0], 0.0, place[2] - w[2])).normalize();
        let off = back.angle_between(-fwd).to_degrees();
        let d = Vec3::from(place).distance(Vec3::from(at));
        eprintln!("replay camera: place {place:?} at {at:?}, {off:.0} degrees off the back, {d:.0} mm");
        assert!((30.0..50.0).contains(&off) && d >= 3999.0 && place[1] < at[1], "place {place:?} at {at:?}");
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: the match's winner's result camera (mode 7 shot 6, PCSX2 t4eng30 ps/win1.jsonl:
    /// TEAM BATTLE, 306 frames) starts 4 m off the winner's point flat, ends 3 m off it a quarter turn on, the eye 400
    /// under the look-at, which stands 300 over the point.
    #[test]
    fn the_match_winners_camera_turns_about_it() {
        let Some(root) = pack() else { return };
        let f = T4Fight::load(&root, [16, 0], [1, 1], None, Arc::default()).unwrap();
        let l = [&*f.lists[0], &*f.lists[1]];
        let mut fight = Fight::new(l, [0.0; 2], 0, 900.0, true);
        fight.camera_events = f.camera_events.clone();
        fight.step(l, [0, 0]);
        let mut cam = kumite_sim::t4::ResultCamera::pick(7, &fight, l, 5, 0, Some(0), Some(0)).unwrap();
        let point = kumite_sim::t4::Camera::point(&fight.p[0], l[0]);
        let flat = |p: [f32; 3]| Vec3::new(p[0] - point[0], 0.0, p[2] - point[2]);
        cam.step(&fight, l, 5, |_| -1.0e9);
        let first = flat(cam.view().0);
        for _ in 0..2000 {
            cam.step(&fight, l, 5, |_| -1.0e9);
        }
        let (place, at, share) = cam.view();
        let last = flat(place);
        eprintln!("result camera: {first:?} .. {last:?}, eye {place:?} at {at:?}");
        assert!((first.length() - 4000.0).abs() < 1.0 && (last.length() - 3000.0).abs() < 5.0, "{first:?} {last:?}");
        assert!((first.angle_between(last).to_degrees() - 90.0).abs() < 1.0 && share == 1.0);
        assert!((at[1] - point[1] - 300.0).abs() < 1.0 && (place[1] - at[1] + 400.0).abs() < 1.0, "{place:?} {at:?}");
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: the hit that K.O.s falls the loser (requirement 0x5E, health 0): Paul on his last
    /// point, walking into Steve's jab, falls until his hips lie under 200 mm (PCSX2 ARCADE, t4eng15 ps/arc.jsonl: the
    /// K.O.'s fall ends with the hips 149 mm over the floor, its lying move after it rises to 477 mm, held) and is not
    /// back in his stance 2 s on.
    #[test]
    fn the_ko_hit_falls_the_loser() {
        let Some(root) = pack() else { return };
        let jab = Pad { buttons: 1, ..Default::default() };
        let mut f = T4Fight::load(&root, [16, 0], [1, 1], None, Arc::default()).unwrap();
        let g = &f;
        let mut fight = Fight::new([&*g.lists[0], &*g.lists[1]], [0.0; 2], 0x4000, 900.0, true);
        fight.p[1].health = 1;
        (f.fight, f.phase) = (fight, Phase::Fight);
        let mut low = f32::MAX;
        for t in 0..150 {
            f.step([if t > 10 && t < 13 { jab } else { Pad::default() }, Pad { left: t < 20, ..Default::default() }]);
            low = low.min(f.fight.p[1].hips[1]);
        }
        let p = &f.fight.p[1];
        assert!(p.health <= 0, "the jab K.O.s");
        assert!(low < 200.0 && p.mv != f.lists[1].stance(), "Paul down: move {}, lowest hips {low}", p.mv);
    }

    /// `OK_T4_PACK` + `OK_T4_CPU_TRACES` (t4ai_re/trace_ai.py's traces: Steve's practice on the Jungle, Paul's on the
    /// Beach, Christie's on the Underground): the walls the CPU senses round it (0x1B9B10: +0x3CC.. after each call) from the
    /// arena's quads as PCSX2's, its places taken into the fight's by the arena's `t4_place`.
    #[test]
    fn the_cpu_senses_the_walls_as_pcsx2() {
        let (Some(root), Some(dir)) = (pack(), std::env::var_os("OK_T4_CPU_TRACES")) else { return };
        let arena = |st: usize| {
            let path = root.join(format!("t4/stage_{st:02}.glb"));
            let quads = kumite_assets::Stage::load(&path).unwrap().t4_quads;
            let walls: Vec<kumite_sim::t4::Wall> = quads.iter().map(|q| (std::array::from_fn(|k| [q[3 * k], q[3 * k + 1], q[3 * k + 2]]), [q[12], q[13], q[14]])).collect();
            // (the glb's JSON chunk: the root node t4_place's matrix, arena metres to the fight's)
            let glb = std::fs::read(&path).unwrap();
            let n = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
            let doc: Value = serde_json::from_slice(&glb[20..20 + n]).unwrap();
            let m = doc["nodes"].as_array().unwrap().iter().find(|n| n["name"] == "t4_place").unwrap()["matrix"].clone();
            let m: Vec<f32> = m.as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as f32).collect();
            (walls, [m[0], m[8], m[12] * 1000.0, m[14] * 1000.0])
        };
        let (mut n, mut same) = (0, 0);
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let st = if name.starts_with("christie") {
                8
            } else if name.starts_with("paul") {
                5
            } else {
                3
            };
            let (walls, [c, s, tx, tz]) = arena(st);
            let t: Value = serde_json::from_slice(&std::fs::read(e.path()).unwrap()).unwrap();
            for f in t["frames"].as_array().into_iter().flatten() {
                let hex = |k: &str| -> Vec<u8> {
                    let h = f[k].as_str().unwrap();
                    (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap()).collect()
                };
                let (me, ai) = (hex("me"), hex("ai"));
                let f32_ = |o: usize| f32::from_le_bytes([me[o], me[o + 1], me[o + 2], me[o + 3]]);
                let (x, z) = (f32_(0xE00), f32_(0xE08));
                let hips = [c * x + s * z + tx, f32_(0xE04), -s * x + c * z + tz];
                let got = kumite_sim::t4::cpu::walls_around(&walls, hips, f32_(0x20) + s.atan2(c));
                let want: Vec<bool> = (0..16).map(|k| ai[0x3CC + 4 * k] != 0).collect();
                n += 1;
                same += (got.as_slice() == want.as_slice()) as usize;
            }
        }
        eprintln!("the walls round the CPU as PCSX2's on {same} of {n} calls");
        assert!(n > 0 && same * 100 >= n * 99);
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: a player K.O.'d by the CPU (STORY BATTLE, ARCADE) reads YOU LOSE, not the
    /// winner's name (PCSX2 t4eng11, story mode).
    #[test]
    fn the_cpus_round_reads_you_lose() {
        let Some(root) = pack() else { return };
        let jab = Pad { buttons: 1, ..Default::default() };
        let mut f = T4Fight::load(&root, [16, 0], [1, 1], None, Arc::default()).unwrap();
        let g = &f;
        let mut fight = Fight::new([&*g.lists[0], &*g.lists[1]], [0.0; 2], 0x4000, 900.0, true);
        fight.p[0].health = 1;
        (f.fight, f.phase, f.solo) = (fight, Phase::Fight, true);
        let (mut texts, mut ko) = (Vec::new(), false);
        for t in 0..1500 {
            f.step([Pad { right: t < 400, ..Default::default() }, if (20..40).contains(&(t % 40)) && t < 400 { jab } else { Pad::default() }]);
            texts.extend(f.banners.iter().map(|b| b.text.clone()));
            ko |= f.fight.p[0].health <= 0;
        }
        assert!(ko, "Paul's jab K.O.s");
        assert!(texts.iter().any(|t| t == "YOU LOSE") && !texts.iter().any(|t| t == "WINS"), "{texts:?}");
    }

    /// The select screen's costume by button (PCSX2 VS: Steve with Square for both sides gives P1 slot 64, P2 65).
    #[test]
    fn costumes_by_button_as_the_select_screen() {
        let list = |n: usize, never: &[usize]| MoveList {
            costumes: (0..n).map(|k| kumite_sim::t4::Costume { file: (!never.contains(&k)).then(String::new), scale: None, roster: None }).collect(),
            ..Default::default()
        };
        let (two, three, four) = (list(2, &[]), list(3, &[]), list(4, &[]));
        assert_eq!([1, 2, 3, 4].map(|b| costume(&two, 16, b, None)), [0, 0, 1, 1]);
        assert_eq!([1, 2, 3, 4].map(|b| costume(&three, 8, b, None)), [0, 2, 1, 1]);
        assert_eq!([1, 2, 3, 4].map(|b| costume(&four, 7, b, None)), [0, 2, 1, 3]);
        // (Violet's four turned by two)
        assert_eq!([1, 2, 3, 4].map(|b| costume(&four, 15, b, None)), [2, 0, 3, 1]);
        // the other side's pick of the same: Steve 1 -> 2, Xiaoyu 3 -> 1
        assert_eq!(costume(&two, 16, 1, Some(0)), 1);
        assert_eq!(costume(&four, 7, 2, Some(2)), 0);
        // Jin's last two never offered: two buttons each
        assert_eq!([1, 2, 3, 4].map(|b| costume(&list(4, &[2, 3]), 9, b, None)), [0, 0, 1, 1]);
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: a round's result puts both roots back on the round's start places (PCSX2 VS
    /// t4eng7 match3: both rounds' results on the area's spots, 2 mm off the start's), the winner in its round win and
    /// the loser in its round lose move from the floor (PCSX2, story mode: Kazuya / Steve / Paul at each round's and the
    /// match's result), and the next round starts where they stand.
    #[test]
    fn the_loser_gets_up_from_the_floor_at_the_result() {
        let Some(root) = pack() else { return };
        let jab = Pad { buttons: 1, ..Default::default() };
        let mut f = T4Fight::load(&root, [16, 0], [1, 1], None, Arc::default()).unwrap();
        let g = &f;
        let start = [g.fight.p[0].root, g.fight.p[1].root];
        let mut fight = Fight::new([&*g.lists[0], &*g.lists[1]], [0.0; 2], 0x4000, 900.0, true);
        fight.p[1].health = 1;
        (f.fight, f.phase) = (fight, Phase::Fight);
        let off = |p: &[kumite_sim::t4::Fighter; 2]| (0..2).map(|k| Vec3::new(p[k].root[0] - start[k][0], 0.0, p[k].root[1] - start[k][1]).length()).fold(0.0, f32::max);
        let lose: Vec<u64> = f.data[1].rounds["round_lose"].as_array().unwrap().iter().filter_map(|o| o["chain"][0]["move"].as_u64()).collect();
        for t in 0..2000 {
            f.step([if t > 10 && t < 13 { jab } else { Pad::default() }, Pad { left: t < 20, ..Default::default() }]);
            if f.phase == Phase::Result(Some(0), 1) {
                let p = &f.fight.p;
                assert!(off(p) < 10.0, "{} mm off the start: moves {} {} roots {:?} {:?} lent {}", off(p), p[0].mv, p[1].mv, p[0].root, p[1].root, p[1].borrowed);
                assert!(lose.contains(&u64::from(p[1].mv)), "Paul's move {} not one of {lose:?}", p[1].mv);
                assert_eq!(p[0].mv, f.data[0].rounds["round_win"][0]["chain"][0]["move"].as_u64().unwrap() as u32);
                assert!(f.visible(0) && f.visible(1), "a round's result shows both");
                f.wins[0] = ROUNDS_TO_WIN;
                assert!(f.visible(0) && !f.visible(1), "the match's result shows its winner alone (PCSX2)");
                f.wins[0] = 1;
            }
            if f.phase == Phase::Start(1) {
                assert_eq!(f.round, 2);
                assert!(off(&f.fight.p) < 10.0, "round 2 starts {} mm off", off(&f.fight.p));
                return;
            }
        }
        panic!("no second round: {:?}", f.phase);
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>` (format with `se.json`): Steve's jab (its sound list 0x6015, 0x700E, 0x2000) as
    /// PCSX2 plays it (practice, t4eng5's SE voice trace): SE 0x14 or 0x15 at its active frame, on the hit SE 0x0E;
    /// guarded SE 0x16 instead.
    #[test]
    fn steves_jab_sounds_as_pcsx2() {
        let Some(root) = pack() else { return };
        let jab = Pad { buttons: 1, ..Default::default() };
        let heard = |p2: Pad| {
            let mut f = T4Fight::load(&root, [16, 0], [1, 1], None, Arc::default()).unwrap();
            let g = &f;
            let fight = Fight::new([&*g.lists[0], &*g.lists[1]], [0.0; 2], 0x4000, 900.0, true);
            (f.fight, f.phase) = (fight, Phase::Fight);
            let mut files = vec![];
            for t in 0..40 {
                f.step([if t > 10 && t < 13 { jab } else { Pad::default() }, p2]);
                files.extend(f.sounds.iter().map(|s| s.file.clone()));
            }
            let id = |n: u16| f.se.get(&n).map(|(p, _)| root.join(p));
            (files, [0xE, 0x14, 0x15, 0x16].map(id))
        };
        let (walk, [hit, s0, s1, guard]) = heard(Pad { left: true, ..Default::default() });
        assert!(walk.iter().any(|f| Some(f) == s0.as_ref() || Some(f) == s1.as_ref()), "the swing: {walk:?}");
        assert!(walk.contains(&hit.unwrap()) && !walk.contains(guard.as_ref().unwrap()), "the hit: {walk:?}");
        let (still, [hit, _, _, guard]) = heard(Pad::default());
        assert!(still.contains(&guard.unwrap()) && !still.contains(&hit.unwrap()), "guarded: {still:?}");
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>` (its lists with `numbers`): the parry walk (0x1A1AE0) by Steve's 296 (frames 1-12 ->
    /// 297 on a high or mid punch, requirement 0xEF 8) against ok_tekken4_converter's guard row 1 (Steve 259, 260, 276
    /// from 1029 mm): put in 296 three frames before the first hit, the dummy takes 297, not that hit's reaction (the
    /// converter's steves_296_parries_a_punch).
    #[test]
    fn steves_296_parries_a_punch() {
        let Some(root) = pack() else { return };
        let f = T4Fight::load(&root, [16, 16], [1, 1], None, Arc::default()).unwrap();
        let l = &*f.lists[0];
        let pad = |k: usize| match k {
            2..=4 => 128,
            8..=12 => 16,
            _ => 0,
        };
        let play = |at: Option<usize>| {
            let mut fight = Fight::new([l, l], [0.0; 2], 0, 1029.0, false);
            fight.dummy = true;
            fight.practice_camera();
            fight.walks([l, l], [pad(0), 0]);
            let mut moves = vec![];
            for k in 1..151 {
                if Some(k) == at {
                    fight.p[1].play(l, 296);
                }
                fight.step([l, l], [pad(k), 0]);
                if moves.last().is_none_or(|m: &(usize, u32)| m.1 != fight.p[1].mv) {
                    moves.push((k, fight.p[1].mv));
                }
            }
            moves
        };
        let guarded = play(None);
        let Some(&(k, r)) = guarded.get(1) else { panic!("row 1 lands no hit: {guarded:?}") };
        let parried = play(Some(k - 3));
        assert!(parried.iter().any(|m| m.1 == 297) && !parried.iter().any(|m| m.1 == r), "guarded {guarded:?}, parried {parried:?}");
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: Steve's jab from 900 mm, a high (+0x154 0x412): Paul standing still guards it
    /// (his stance's +0xC8 0x1952 keeps 0x10 as a player's, PCSX2 VS: no damage), Paul holding forward (his walk, no
    /// guard) takes its damage, which practice's DAMAGE line shows at 100 %.
    #[test]
    fn steves_jab_hits_and_is_guarded() {
        let Some(root) = pack() else { return };
        let jab = Pad { buttons: 1, ..Default::default() };
        let dealt_with = |p2: Pad, guard_damage: bool| {
            let mut f = T4Fight::load(&root, [16, 0], [1, 1], None, Arc::default()).unwrap();
            let g = &f;
            let fight = Fight::new([&*g.lists[0], &*g.lists[1]], [0.0; 2], 0x4000, 900.0, true);
            (f.fight, f.phase) = (fight, Phase::Fight);
            f.fight.guard_damage = guard_damage;
            for t in 0..60 {
                f.step([if t > 10 && t < 13 { jab } else { Pad::default() }, p2]);
            }
            (HEALTH - f.fight.p[1].health, f.damage)
        };
        let dealt = |p2: Pad| dealt_with(p2, false);
        assert_eq!(dealt(Pad::default()), (0, (0, 0)), "Paul standing still guards the high");
        // (GUARD DAMAGE: the guarded jab's chip, its damage / 10 + 2: 0x1A4A5C)
        assert_eq!(dealt_with(Pad::default(), true).0, 2, "GUARD DAMAGE's chip");
        // (Paul on the right: forward is left)
        let (d, line) = dealt(Pad { left: true, ..Default::default() });
        assert!(d > 0 && line == (d as u32, 100), "Paul walking in takes it: {d}, DAMAGE {line:?}");
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: Lei's jabs on practice's dummy of +0x1A1 (setting 5, PCSX2 t4fx12 state 60), the
    /// first out of reach: both others guarded, as PCSX2's: leaving Lei's guard reaction 692 (Lei's list) reads that
    /// move's +0x28 there, not Steve's own 692 (a fall: its turn back), so Steve does not turn its back on Lei.
    #[test]
    fn the_dummy_guards_jab_after_jab() {
        let Some(root) = pack() else { return };
        let mut f = T4Fight::load(&root, [2, 16], [1, 1], None, Arc::default()).unwrap();
        f.practice(None);
        f.fight.p[1].auto_guard = true;
        let mut kinds = Vec::new();
        for t in 0..240 {
            let jab = matches!(t % 80, 10..13);
            f.step([Pad { buttons: u8::from(jab), ..Default::default() }, Pad::default()]);
            kinds.extend(f.fight.p[1].sparks.iter().map(|s| s.kind).filter(|k| matches!(k, 0 | 5)));
        }
        assert_eq!(kinds, [5, 5]);
        // (the guarded jab's mark: HIGH, gone after 60 frames)
        assert!(f.marks.iter().all(|m| m.kind == 0 && m.guarded && m.age < Mark::LIFE), "{:?}", f.marks);
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: PCSX2's practice state 60 (t4fx11's sess11 runs, Shinjuku's fight frame) as
    /// `--start` places it: the camera steps before the move steps (its jump as Lei leaves the stance is PCSX2's, a
    /// frame after the switch), GUARD ALL holds back only over Lei's active frames (Steve's guard 692 runs its 29
    /// frames, no walk back), and Steve's fall after Lei's d/f+2 lands with PCSX2's dust at its frame 48.
    #[test]
    fn state_60_plays_as_pcsx2() {
        let Some(root) = pack() else { return };
        let start = Start {
            root: [-16348.85, 5907.54],
            facing: 50379,
            frame: 155,
            hips: [-17248.5, 5954.7],
            camera: Some(([-17283.5, 1000.4, 2009.5], [-17203.5, 1027.2, 6008.6], 32977, 70)),
            frame2: 19,
            rise: 0.0,
        };
        let run = |button: u8, down: bool, guard: bool, frames: usize| {
            let mut f = T4Fight::load(&root, [2, 16], [3, 1], None, Arc::default()).unwrap();
            f.practice(Some(start));
            f.fight.dummy_guards = guard;
            let mut out = Vec::new();
            for t in 0..frames {
                let press = (10..13).contains(&t);
                let p1 = Pad { buttons: if press { button } else { 0 }, down: press && down, right: press && down, ..Default::default() };
                let back = Pad { left: f.on_left(1), right: !f.on_left(1), ..Default::default() };
                let p2 = if guard && f.fight.p[0].level() & 0x10 != 0 { back } else { Pad::default() };
                f.step([p1, p2]);
                let (eye, _, _) = f.camera();
                out.push((eye * 1000.0, f.fight.p[1].mv, f.fight.p[1].frame, f.fight.p[1].sparks.iter().filter(|s| s.kind == kumite_sim::t4::Spark::DUST).count()));
            }
            out
        };
        // (PCSX2's eye x / z at records 12 and 13, Lei's jab entered at 12)
        let jab = run(1, false, true, 52);
        for (k, x, z) in [(12, -17069.0, 1984.0), (13, -17178.0, 1951.0)] {
            let e = jab[k - 1].0;
            assert!((e.x - x).abs() < 5.0 && (e.z - z).abs() < 5.0, "record {k}: {e}");
        }
        assert_eq!((jab[47].1, jab[47].2), (692, 29), "the guard reaction runs to its frame 29");
        assert_eq!(jab[50].1, 121, "then the stance, no walk back");
        let launch = run(2, true, false, 80);
        let dust: Vec<_> = launch.iter().enumerate().filter(|(_, r)| r.3 > 0).map(|(k, r)| (k + 1, r.2)).collect();
        assert_eq!(dust, [(74, 48)], "the landing's dust at PCSX2's record 74, the fall's frame 48");
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: PCSX2's state 60 (t4fx13's sess13 s60_hit): Lei's jab hits Steve, who is taller,
    /// so its hand is aimed up (0x187808): the hit's point is the attack segment's end PCSX2 had at record 19 (y 1366
    /// over the floor; 1327 without the aim).
    #[test]
    fn the_jab_hits_where_pcsx2s_does() {
        let Some(root) = pack() else { return };
        // (sess13's record 0 as t4fx15's ours15.py places it)
        let start = Start {
            root: [-16307.5, 5705.2],
            facing: 50379,
            frame: 70,
            hips: [-17311.7, 6012.9],
            camera: Some(([-16871.1, 1000.1, 1859.8], [-16791.0, 1026.2, 5858.9], 32977, 68)),
            frame2: 80,
            rise: 0.0,
        };
        let mut f = T4Fight::load(&root, [2, 16], [3, 1], None, Arc::default()).unwrap();
        f.practice(Some(start));
        let mut hit = None;
        for t in 0..30 {
            // (the tables' pad k at step k + 1)
            let p1 = Pad { buttons: u8::from((11..14).contains(&t)), ..Default::default() };
            f.step([p1, Pad::default()]);
            hit = hit.or(f.fight.p[1].sparks.iter().find(|s| s.kind == 0).map(|s| s.at));
        }
        let at = hit.expect("the jab hits");
        assert!((at[0] + 17464).abs() <= 5 && (at[1] - 1366).abs() <= 2 && (at[2] - 5962).abs() <= 5, "{at:?}");
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: the same jab as drawn: the arm reaches its aim too (0x186D78 on upper and lower
    /// arm), the hand 30-45 mm over the rules' pose at the hit as PCSX2's (t4fx16 s60_hit), the other limbs as posed.
    #[test]
    fn the_jabs_drawn_hand_is_aimed_up() {
        let Some(root) = pack() else { return };
        let start = Start {
            root: [-16307.5, 5705.2],
            facing: 50379,
            frame: 70,
            hips: [-17311.7, 6012.9],
            camera: Some(([-16871.1, 1000.1, 1859.8], [-16791.0, 1026.2, 5858.9], 32977, 68)),
            frame2: 80,
            rise: 0.0,
        };
        let mut f = T4Fight::load(&root, [2, 16], [3, 1], None, Arc::default()).unwrap();
        f.practice(Some(start));
        for t in 0..30 {
            let p1 = Pad { buttons: u8::from((11..14).contains(&t)), ..Default::default() };
            f.step([p1, Pad::default()]);
            if f.fight.p[1].sparks.iter().any(|s| s.kind == 0) {
                break;
            }
        }
        let p = &f.fight.p[0];
        let (posed, drawn) = (p.mats(), p.drawn_mats(f.list(0)));
        let rise = |k: usize| drawn[k][3][1] - posed[k][3][1];
        assert!([8, 12].iter().any(|&k| (25.0..50.0).contains(&rise(k))), "{:?}", [rise(8), rise(12)]);
        assert!([16, 20].iter().all(|&k| rise(k).abs() < 1e-3), "{:?}", [rise(16), rise(20)]);
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: PCSX2's Underground state (t4fx15's sess15 und_guard, GUARD ALL): Christie guards
    /// Christie's 1 (594's 30 frames), turning toward her (turn mode 8 to the motion's end, the file's +0x1C being 0),
    /// then her stance's drift goes where PCSX2's does: her hips within 2 mm of PCSX2's to record 83 (207 mm off without
    /// the turn).
    #[test]
    fn the_guard_turns_as_pcsx2s() {
        let Some(root) = pack() else { return };
        // (sess15's record 0 as t4fx15's ours15.py places it)
        let start = Start {
            root: [-986.91, 0.0],
            facing: 16385,
            frame: 84,
            hips: [197.06, 373.03],
            camera: Some(([-640.30, 1081.63, 4013.57], [-516.61, 1047.86, 15.62], 64699, 104)),
            frame2: 84,
            rise: 95.0,
        };
        let mut f = T4Fight::load(&root, [8, 8], [3, 1], None, Arc::default()).unwrap();
        f.practice(Some(start));
        f.fight.dummy_guards = true;
        // (PCSX2's P2 hips x / z at records in the guard, at its end and along the drift after it)
        let ps2 = [(26, 607.5, 585.6), (51, 687.4, 664.3), (60, 797.7, 545.7), (70, 946.2, 549.1), (83, 998.8, 527.7)];
        let mut off = vec![];
        for t in 1..=83 {
            let p1 = Pad { buttons: u8::from((11..14).contains(&t)), ..Default::default() };
            let back = Pad { left: f.on_left(1), right: !f.on_left(1), ..Default::default() };
            let level = f.fight.p[0].level();
            let p2 = if level & 0x10 != 0 {
                back
            } else if level & 8 != 0 {
                Pad { down: true, ..back }
            } else {
                Pad::default()
            };
            f.step([p1, p2]);
            let h = f.fight.p[1].hips;
            if let Some(&(_, x, z)) = ps2.iter().find(|r| r.0 == t) {
                off.push((t, (h[0] - x).hypot(h[2] - z)));
            }
        }
        assert_eq!(f.fight.p[1].mv, 122, "Christie back in her stance");
        assert!(off.iter().all(|o| o.1 <= 2.0), "P2's hips off PCSX2's (record, mm): {off:?}");
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: PCSX2's Laboratory state 61 (t4fx13's sess13 lab_counter: Hwoarang's jab into Jin's
    /// d/f+1): the counter hit's 6 (120 %) and COUNTER from record 24 (119 frames left), as PCSX2's HUD (this run is a
    /// step behind the records: Jin's reaction starts at its step 25, PCSX2's record 24).
    #[test]
    fn a_counter_hit_shows_counter() {
        let Some(root) = pack() else { return };
        let start =
            Start { root: [-2107.9, 1.2], facing: 16381, frame: 42, hips: [-1081.8, 7.5], camera: Some(([-1602.3, 1000.3, 4000.5], [-1601.9, 1047.5, 0.8], 65535, 123)), frame2: 102, rise: 0.0 };
        let mut f = T4Fight::load(&root, [6, 9], [3, 1], None, Arc::default()).unwrap();
        f.practice(Some(start));
        let mut seen = Vec::new();
        for t in 0..30 {
            // (the tables' pad k at step k + 1, as `--p1` / `--p2` give them)
            let p1 = Pad { buttons: u8::from((13..16).contains(&t)), ..Default::default() };
            let p2 = Pad { down: (9..13).contains(&t), left: (9..13).contains(&t), buttons: u8::from((11..13).contains(&t)), ..Default::default() };
            f.step([p1, p2]);
            seen.push((f.damage, f.lines[0], f.fight.p[1].frame));
        }
        // (PCSX2's record 24, the step where Jin's counter reaction is at its frame 1: the HUD a frame after the hit)
        assert_eq!(seen[24], ((6, 120), 119, 1), "record 24: {:?}", &seen[20..]);
        assert_eq!(seen[23].0, (0, 0), "nothing at the hit's own frame: {:?}", &seen[20..]);
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: Shinjuku's phone booth (POS record 2) breaks as PCSX2's does: Lei's hits throw
    /// Steve into it (practice, Steve's back to its glass: PCSX2 Shinjuku x -6650, z -1700), its waits spent crack its
    /// glass (node 204 shown, 203 hidden), then break it whole (its nodes hidden) and take its walls away; the other
    /// booths stay whole.
    #[test]
    fn a_phone_booth_cracks_then_breaks() {
        let Some(root) = pack() else { return };
        let stage = kumite_assets::Stage::load(&root.join("t4/stage_04.glb")).unwrap();
        let mut f = T4Fight::load(&root, [2, 16], [3, 1], None, Arc::default()).unwrap();
        f.set_walls(stage.t4_quads.iter().map(|q| (std::array::from_fn(|k| [q[3 * k], q[3 * k + 1], q[3 * k + 2]]), [q[12], q[13], q[14]])).collect());
        f.set_breaks(kumite_sim::breaks::Breaks::from_pack(&stage.t4_breaks));
        f.debris = tekken::t4::debris::Debris::from_pack(&stage.t4_breaks);
        let walls = f.fight.p[0].walls_len();
        assert_eq!((f.breaks().records.len(), f.breaks().shown(204), f.breaks().shown(203)), (5, false, true));
        f.practice(Some(Start { root: [1877.9, -1865.8], facing: 24554, frame: 1, hips: [2622.0, -2606.7], camera: None, frame2: 0, rise: 0.0 }));
        let pads = tekken::parse_script("1*2,n*20,1*2,n*20,2*2,n*20,4*3,n*40,1+2*3,n*60,3+4*3,n*60,4*3,n*40").unwrap();
        let (mut cracked, mut flying) = (None, 0);
        for (t, p) in pads.iter().enumerate() {
            f.step([*p, Pad::default()]);
            if cracked.is_none() && f.breaks().shown(204) {
                cracked = Some(t);
            }
            flying = flying.max(f.debris.pieces().count());
        }
        // (the crack's shards (kind 3, 56 pieces) and the break's panes and bars (kind 4, 48), each once)
        assert!(flying >= 48, "debris flying: {flying}");
        let b = f.breaks();
        assert!(cracked.is_some_and(|t| t < 160) && !b.shown(203), "cracked at {cracked:?}");
        assert!(b.ended(1) && !b.shown(204) && !b.shown(201), "broken whole");
        assert!((0..5).filter(|&k| k != 1).all(|k| !b.ended(k)), "the others whole");
        assert_eq!(f.fight.p[0].walls_len(), walls - 4, "its four quads out of the walls");
        // Tekken Tag's walk grid: the booth's inside blocked till its cells are freed (its break, kumite_sim)
        let w = stage.walls.as_ref().unwrap();
        let mut grid = kumite_sim::Walls { origin: w.origin, cell: w.cell, size: w.size, rows: w.rows.clone(), segments: vec![] };
        let r = &b.records[1];
        let inside = Vec3::new(r.at[0], 0.0, r.at[2]);
        assert!(grid.blocked(inside), "the booth's inside blocked");
        grid.free(&r.cells);
        assert!(!grid.blocked(inside), "walked into once broken");
    }

    /// PRACTICE's mark (0x24E970): the ring at 1.2 by frame 2 and gone by 60, the burst at 2.4, the label at half alpha
    /// by its end; the attacker's level picks HIGH / MIDDLE / LOW / !.
    #[test]
    fn a_mark_grows_and_fades_as_the_ps2s() {
        let at = |age| Mark { kind: 0, at: Vec3::ZERO, guarded: false, age }.look();
        assert_eq!(at(0), [(1.0, 1.0, 0.0), (1.0, 1.0, 0.0), (1.0, 1.0, 0.0)]);
        assert_eq!(at(2)[0], (1.2, 0.6, 0.0));
        assert_eq!(at(2)[1].0, 2.4);
        let [ring, burst, label] = at(Mark::LIFE);
        assert_eq!((ring.1, burst.1, label.1), (0.0, 0.0, 0.5));
        assert_eq!([0x412, 0x217, 0x31F, 0x10F, 0x706, 0x800].map(Mark::kind), [0, 1, 2, 3, 4, 1]);
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`, `T4_PS2_TRACE=<a PCSX2 practice trace>` (t4eng14's ps/session.py, placed in the
    /// pack's arena by ps/placed.py: fighters, stage glb, the area's spots, the pad script, per frame each side's move,
    /// whether it plays the opponent's list, hips x / z (mm) and health): the live fight (practice: its dummy, the
    /// stage's walls, the pads through the screen side) frame by frame against PCSX2. Prints the frames that differ.
    #[test]
    fn a_ps2_trace_plays_as_pcsx2() {
        let (Some(root), Some(path)) = (pack(), std::env::var_os("T4_PS2_TRACE")) else { return };
        let t: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let ids = [0, 1].map(|k| t["fighters"][k].as_u64().unwrap() as usize);
        let stage = kumite_assets::Stage::load(Path::new(t["stage"].as_str().unwrap())).unwrap();
        let floor = kumite_sim::Floor { triangles: stage.floor.iter().map(|t| t.map(|v| v * tekken::UNITS)).collect(), ..Default::default() };
        let mut f = T4Fight::load(&root, ids, [1, 1], Some(Arc::new(floor)), Arc::default()).unwrap();
        f.set_walls(stage.t4_quads.iter().map(|q| (std::array::from_fn(|k| [q[3 * k], q[3 * k + 1], q[3 * k + 2]]), [q[12], q[13], q[14]])).collect());
        f.practice_trace(std::array::from_fn(|k| t["spots"][k].as_f64().unwrap() as f32), [0, 1].map(|k| t["frames"][k].as_u64().unwrap_or(1) as u32));
        let pads = tekken::parse_script(t["script"].as_str().unwrap()).unwrap();
        let rows = t["rows"].as_array().unwrap();
        let (mut moves, mut lent, mut far, mut health) = ([0; 2], [0; 2], [0; 2], [0; 2]);
        // (t4eng15's traces: the camera's place and look-at, y over the hips' mean)
        let (cams, mut cam_off) = (t["cams"].as_array(), [0.0f32; 4]);
        for (k, r) in rows.iter().enumerate() {
            // (the trace writes a frame's pad once the PS2 read that frame's: it is read a frame later)
            f.step([k.checked_sub(1).and_then(|j| pads.get(j)).copied().unwrap_or_default(), Pad::default()]);
            for i in 0..2 {
                let ps = |j: usize| r[i * 5 + j].as_f64().unwrap();
                let p = &f.fight.p[i];
                let d = ((p.hips[0] - ps(2) as f32).powi(2) + (p.hips[2] - ps(3) as f32).powi(2)).sqrt();
                // (a mirror match's lists are one: no side plays the other's; the move as +0xC0 points, effect 0x6E's)
                let wrong = [p.motion_move() != ps(0) as u32, ids[0] != ids[1] && p.borrowed != (ps(1) != 0.0), d > 50.0, p.health != ps(4) as i32];
                if wrong.iter().take(2).chain(wrong.get(3)).any(|&w| w) && moves.iter().chain(&health).sum::<u32>() < 40 {
                    eprintln!(
                        "frame {k} P{}: move {} / {}, lent {} / {}, hips {:?} / [{}, {}] ({d:.0} mm), health {} / {}",
                        i + 1,
                        p.motion_move(),
                        ps(0),
                        p.borrowed,
                        ps(1),
                        p.hips,
                        ps(2),
                        ps(3),
                        p.health,
                        ps(4)
                    );
                }
                for (n, w) in [&mut moves, &mut lent, &mut far, &mut health].into_iter().zip(wrong) {
                    n[i] += u32::from(w);
                }
            }
            if let Some(c) = cams.and_then(|c| c.get(k)) {
                let c: Vec<f32> = (0..6).map(|j| c[j].as_f64().unwrap() as f32).collect();
                let ((e, a), hy) = (f.fight.camera(), (f.fight.p[0].hips[1] + f.fight.p[1].hips[1]) / 2.0);
                let off = |p: [f32; 3], q: &[f32]| Vec3::new(p[0] - q[0], p[1] - hy - q[1], p[2] - q[2]).length();
                let (de, da) = (off(e, &c[..3]), off(a, &c[3..]));
                cam_off = [cam_off[0] + de, cam_off[1].max(de), cam_off[2] + da, cam_off[3].max(da)];
            }
        }
        eprintln!("{} frames: moves off {moves:?}, lists off {lent:?}, hips 50 mm off {far:?}, health off {health:?}", rows.len());
        if cams.is_some() {
            let n = rows.len().max(1) as f32;
            eprintln!("camera: place {:.0} mm off on average ({:.0} at most), look-at {:.0} ({:.0})", cam_off[0] / n, cam_off[1], cam_off[2] / n, cam_off[3]);
        }
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: Paul guarding Steve's jab plays Steve's guard reaction from Steve's list (0x1A6588,
    /// 0x1A03E8), never his own move of that number (Paul's 261 is a kick: it hit Steve back), and his stance again
    /// after it (the shortcut: his own list).
    #[test]
    fn a_reaction_is_the_hitters_list_move() {
        let Some(root) = pack() else { return };
        let mut f = T4Fight::load(&root, [16, 0], [1, 1], None, Arc::default()).unwrap();
        let g = &f;
        let fight = Fight::new([&*g.lists[0], &*g.lists[1]], [0.0; 2], 0x4000, 900.0, true);
        (f.fight, f.phase) = (fight, Phase::Fight);
        let mut lent = false;
        for t in 0..120 {
            f.step([if t > 10 && t < 13 { Pad { buttons: 1, ..Default::default() } } else { Pad::default() }, Pad::default()]);
            lent |= f.fight.p[1].borrowed;
        }
        assert!(lent, "Paul's guard reaction is from Steve's list");
        assert_eq!(f.fight.p[0].health, HEALTH, "Paul's guard does not hit Steve");
        assert!(!f.fight.p[1].borrowed && f.fight.p[1].mv == f.lists[1].stance(), "Paul back in his own stance: {}", f.fight.p[1].mv);
    }

    fn head_direction(f: &T4Fight, k: usize) -> (Vec3, Vec3) {
        let head = |i| {
            let (pose, place) = f.pose(i);
            place * pose[f.bones[i][3]]
        };
        let (a, b) = (head(k), head(1 - k));
        (a.x_axis.truncate().normalize(), (b.w_axis - a.w_axis).truncate().normalize())
    }

    #[test]
    fn head_follows_an_opponent_through_a_knockout_and_replay() {
        let Some(root) = pack() else { return };
        let mut f = T4Fight::load(&root, [16, 0], [1, 1], None, Arc::default()).unwrap();
        f.fight = Fight::new([&f.lists[0], &f.lists[1]], [0.0; 2], 0x4000, 900.0, true);
        f.fight.p[1].health = 1;
        f.phase = Phase::Fight;
        let mut low = 0;
        let mut replay = 0;
        for t in 0..360 {
            f.step([Pad { buttons: u8::from(t > 10 && t < 13), ..Default::default() }, Pad { left: t < 20, ..Default::default() }]);
            if matches!(f.phase, Phase::Result(..) | Phase::Won(_)) {
                break;
            }
            let (face, target) = head_direction(&f, 0);
            let p = &f.shown().p[1];
            if p.health <= 0 && p.bone(4)[1] < 350.0 && target.y < -0.25 {
                assert!(face.y < -0.12 && face.dot(target) > 0.85, "{t} {:?} face {face:?}, target {target:?}", f.phase);
                assert_eq!(p.facing_mats(f.list(1)), p.drawn_mats(f.list(1)), "a KO'd fighter keeps the authored fall");
                if matches!(f.phase, Phase::Replay(..)) {
                    replay += 1;
                } else {
                    low += 1;
                }
            }
        }
        assert!(low > 10 && replay > 0, "grounded samples live {low}, replay {replay}");
    }

    #[test]
    fn head_tracks_both_ways_while_attacking_and_getting_back_up() {
        let Some(root) = pack() else { return };
        let mut f = T4Fight::load(&root, [14, 0], [1, 1], None, Arc::default()).unwrap();
        for k in 0..2 {
            f.practice(None);
            let o = 1 - k;
            for t in 0..100 {
                if (10..65).contains(&t) {
                    f.fight.p[o].crossover_down(&f.lists[o]);
                }
                if t == 65 {
                    let stance = f.lists[o].stance();
                    f.fight.p[o].play(&f.lists[o], stance);
                }
                let mut pads = [Pad::default(); 2];
                if t == 30 {
                    pads[k].buttons = 1;
                }
                f.step(pads);
                let (face, target) = head_direction(&f, k);
                if t == 35 {
                    assert_ne!(f.fight.p[k].mv, f.lists[k].stance(), "the observer is mid-jab");
                }
                assert!(face.is_finite() && target.is_finite());
                if (22..64).contains(&t) {
                    assert!(target.y < -0.2 && face.y < -0.12 && face.dot(target) > 0.90, "{k} {t} face {face:?}, target {target:?}");
                }
                if t == 99 {
                    assert!(face.y.abs() < 0.2 && face.dot(target) > 0.97);
                }
            }
        }
    }

    /// `OK_T4_PACK`: with the opponent 155 degrees behind (PCSX2 Hon-Maru, t4eng22),
    /// the rules keep their own turn and the face aims at the other fighter.
    #[test]
    fn the_drawn_head_looks_at_the_opponent_behind() {
        let Some(root) = pack() else { return };
        let mut f = T4Fight::load(&root, [14, 14], [1, 1], None, Arc::default()).unwrap();
        f.practice(None);
        let turned = f.fight.p[0].facing.wrapping_add(0x6E00);
        for _ in 0..60 {
            (f.fight.p[0].facing, f.fight.p[0].yaw) = (turned, turned);
            f.step([Pad::default(); 2]);
        }
        let p = &f.fight.p[0];
        let (pose, place) = f.pose(0);
        let n = f.bones[0][3];
        let world = |m: Mat4| Mat4::from_scale(Vec3::splat(tekken::UNITS)) * place * m;
        let (drawn, rules) = (world(pose[n]), Mat4::from_cols_array_2d(&p.mats()[4]));
        let clip = world(f.node_pose(0, f.lists[0].motion_of(p.mv), p.frame - 1)[n]);
        let collision = Mat4::from_cols_array_2d(&p.drawn_mats(f.list(0))[4]);
        assert!((collision.w_axis - rules.w_axis).length() < 1.0 && (collision.x_axis - rules.x_axis).length() < 1e-3);
        let target = (Vec3::from(f.fight.p[1].bone(4)) - drawn.w_axis.truncate()).normalize();
        assert!(drawn.x_axis.truncate().dot(target) > 0.98, "face {drawn:?}, target {target:?}");
        assert!((clip.x_axis - rules.x_axis).length() > 0.3, "the look-at turns the head off the motion's");
    }

    /// `OK_T4_PACK=<a Tekken 4 pack>`: VS against the CPU at MEDIUM (ARCADE's last stage's parameters: GAME DIFFICULTY 1,
    /// stage 7), Steve against Steve's CPU with P1 idle for a minute of fighting: the CPU deals damage and never goes
    /// longer without a new attack button than PCSX2's at that level (practice, both sides the CPU, 3600 frames: 248;
    /// stage 0's, which VS played before, went 267-431 in ours)
    #[test]
    fn the_vs_cpu_keeps_attacking() {
        let Some(root) = pack() else { return };
        let mut f = T4Fight::load(&root, [16, 16], [1, 2], None, Arc::default()).unwrap();
        f.set_cpu([false, true], Level { mode: 2, difficulty: 1, stage: 7 });
        f.rounds_to_win = u32::MAX;
        let (mut n, mut prev, mut since, mut gap, mut hurt) = (0, 0u16, 0u32, 0u32, 0);
        let mut health = f.fight.p[0].health;
        while n < 3600 {
            f.step([Pad::default(); 2]);
            if f.phase != Phase::Fight {
                continue;
            }
            let held = f.fight.cpu.as_ref().map_or(0, |c| c.side[1].pad());
            since = if held & !prev & 0xF0 != 0 { 0 } else { since + 1 };
            (gap, prev, n) = (gap.max(since), held, n + 1);
            hurt += (health - f.fight.p[0].health).max(0);
            health = f.fight.p[0].health;
        }
        assert!(hurt > 0, "the CPU hits the idle player");
        assert!(gap <= 248, "{gap} frames without an attack");
    }
}

#[cfg(test)]
mod facial_tests {
    use super::*;
    #[test]
    #[ignore = "requires OK_T4_PACK"]
    fn hwoarang_speaks_blinks_and_replay_keeps_his_expression() -> anyhow::Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_T4_PACK").context("OK_T4_PACK")?).join("assets");
        for costume in [0, 1] {
            let mut f = T4Fight::load(&root, [6, 6], [costume, costume], None, Arc::new(vec![]))?;
            let lists = [&*f.lists[0], &*f.lists[1]];
            anyhow::ensure!(lists[0].faces.own.as_ref().is_some_and(|b| b.clips.len() >= 9));
            f.fight.p[0].play(lists[0], 1029);
            let mut jaw = Vec::new();
            for _ in 0..130 {
                f.fight.step(lists, [0, 0]);
                let face = &f.fight.p[0].face;
                anyhow::ensure!(face.motion == 0x4001, "entrance facial clip must stay in sync with its body");
                let (pose, _) = f.rigid_pose(0);
                anyhow::ensure!(pose.iter().all(|m| m.is_finite()));
                let node = f.bones[0][84];
                let parent = f.parents[0][node].context("jaw parent")?;
                let local = pose[parent].inverse() * pose[node];
                jaw.push(local);
                // Snapshot restoration is exact, including smoothing history.
                let snapshot = f.fight.clone();
                let before = pose;
                f.fight.step(lists, [0, 0]);
                f.fight = snapshot;
                anyhow::ensure!(before == f.rigid_pose(0).0);
            }
            let first = jaw.first().context("jaw")?;
            anyhow::ensure!(jaw.iter().any(|m| (m.y_axis - first.y_axis).length() > 0.01), "jaw must articulate relative to head");
            f.fight.p[0].play(lists[0], lists[0].stance());
            let mut blink = false;
            for _ in 0..120 {
                f.fight.step(lists, [0, 0]);
                blink |= f.fight.p[0].face.motion == 0 && f.fight.p[0].face.frame == 2.0;
            }
            anyhow::ensure!(blink, "stance must blink after speech finishes");
        }
        Ok(())
    }
}
