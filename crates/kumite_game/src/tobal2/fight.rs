//! Local two-player battle. Positions are in the original motion units.
//! Animation clocks, strikes and movement come from the disc. Guard,
//! collision radii, CPU decisions and round rules are provisional.
use super::{
    action::{Moves, Phase},
    commands::{Directional, History},
    links::{FollowUp, Links},
    motion::MAX_CHANNELS,
};
use anyhow::{ensure, Context, Result};
use glam::{Vec2, Vec3};
use kumite_sim::input::Pad;
use ok_tobal2_converter::{
    attacks::Attacks,
    reaction::{self, Reactions},
};
use std::{collections::BTreeMap, path::Path};

/// All 106 original recordings store 0x100 in both health fields.
/// Move scripts express damage in these units.
pub const HEALTH: i32 = 256;
/// Approximate the support boundary of the 3,072-wide PS1 ring.
/// Walking off an edge starts a fall while health is still intact.
pub const EDGE: f32 = 8192.;
use ok_tobal2_converter::geometry::{Dimensions, Geometry};
pub use ok_tobal2_converter::roster::{Character, CATALOG_FILE, PLAYABLE, QUEST_START, STARTERS};
pub mod group;
pub mod guest;

pub fn catalog(root: &Path) -> Result<Vec<Character>> {
    let path = root.join(CATALOG_FILE);
    if !kumite_fs::exists(&path) {
        return Ok(STARTERS.iter().map(|s| Character { name: s.name.to_owned(), models: s.models, bank: s.bank }).collect());
    }
    ok_tobal2_converter::roster::parse(&kumite_fs::read(&path)?)
}
struct Contacts {
    dimensions: Dimensions,
    points: Vec<(usize, Vec3)>,
}
impl Contacts {
    fn read(root: &Path, model: usize) -> Result<Self> {
        let data = kumite_fs::read(&root.join(format!("parts/{model:04}_000.bin")))?;
        let (dimensions, mesh) = Geometry::fighter(&data).context("Invalid battle model")?;
        ensure!(mesh.vertices.iter().all(|v| v.bone < 65), "Invalid joint");
        let points = mesh.vertices.into_iter().map(|v| (v.bone, Vec3::from_array(v.position.map(|n| n as f32)))).collect();
        Ok(Self { dimensions, points })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pick {
    pub slot: usize,
    pub alternate: bool,
}
impl Pick {
    pub const fn first(slot: usize) -> Self {
        Self { slot, alternate: false }
    }
}
pub const DEFAULT_MATCH: [Pick; 2] = [Pick::first(0), Pick::first(1)];
// Pelvis height divided by the motion's vertical channel, measured at
// neutral in a fresh versus match for each slot, in selection order.
const SCALE: [f32; STARTERS.len()] = [0.945, 0.929, 1.101, 1.042, 0.874, 1.05, 1.078, 0.945, 1.093, 1.015];
const START: [Vec2; 2] = [Vec2::new(-1024., 0.), Vec2::new(1024., 0.)];
const WALK: [u16; 4] = [8, 9, 11, 12];
const STRIDE: [u16; 4] = [14, 13, 15, 16];

#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub points: [Vec3; 6],
    pub angles: [Vec3; 14],
    phase: Phase,
}
impl Pose {
    fn center(&mut self) {
        let root = self.points[0];
        for v in &mut self.points {
            *v -= Vec3::new(root.x, 0., root.z)
        }
    }
    fn mix(mut self, to: &Self, weight: f32) -> Self {
        for (v, t) in self.points.iter_mut().zip(to.points) {
            *v = v.lerp(t, weight)
        }
        for (v, t) in self.angles.iter_mut().zip(to.angles) {
            let tau = std::f32::consts::TAU;
            let d = t - *v;
            *v += (d - (d / tau).round() * tau) * weight;
        }
        self.phase = to.phase;
        self
    }
}
#[derive(Clone, Copy, Default)]
struct Impact {
    rows: [u8; 2],
    angle: u16,
}
impl Impact {
    fn read(script: &[u8]) -> Self {
        if let [4, height, _, _, lo, hi, _, _, 0x20, _, _, _, ordinary, _, counter, ..] = script {
            // Zero on a body blow delegates to a contextual response.
            // Use a standing recoil until airborne responses are decoded.
            let row = |id: u8| if id == 0 && *height == 1 { 14 } else { id };
            Self { rows: [row(*ordinary), row(*counter)], angle: u16::from_le_bytes([*lo, *hi]) }
        } else {
            Self::default()
        }
    }
    fn quadrant(self, from: Vec2, to: Vec2) -> u8 {
        let offset = ((-to).angle_to(from) * 4096. / std::f32::consts::TAU).round() as i32;
        (((i32::from(self.angle) + offset + 512) >> 10) & 3) as u8
    }
}

struct Motion {
    impact: Impact,
    cast: Option<(usize, i32)>,
    frames: Vec<Pose>,
    links: Links,
    damage: i32,
    height: u8,
}
impl Motion {
    fn read(bank: &Moves<'_>, id: u16, skeleton: Option<&Dimensions>) -> Result<Self> {
        let play = bank.select(id)?;
        ensure!(play.frames() > 0, "Empty Tobal 2 motion");
        let mut frames = Vec::with_capacity(play.frames() as usize);
        let mut buf = [0; MAX_CHANNELS];
        for n in 1..=play.frames() {
            let frame = play.frame(n, &mut buf)?;
            ensure!(matches!(frame.pose.positions.len(), 1 | 6) && frame.pose.angles.len() >= 14, "Unsupported pose {id:#x}");
            let v = |p: [i16; 3]| Vec3::from_array(p.map(f32::from));
            let points = if frame.pose.positions.len() == 1 {
                super::rig::chain_targets(v(frame.pose.positions[0]), frame.pose.angles, skeleton.context("missing skeleton for joint rotations")?)
            } else {
                std::array::from_fn(|i| v(frame.pose.positions[i]))
            };
            frames.push(Pose { points, angles: std::array::from_fn(|i| v(frame.pose.angles[i]) * (std::f32::consts::TAU / 4096.)), phase: frame.phase });
        }
        let (height, damage) = match play.action().script {
            [4, h, d, ..] => (*h, i32::from(*d)),
            _ => (1, 0),
        };
        // 0x1c is a cast. There is no active melee phase. Use the command
        // time and damage independently of ordinary 0x04 hit windows.
        let cast = match play.action().script {
            [0x1c, damage, release, ..] if *damage != 0 => Some((usize::from(*release).clamp(1, frames.len()), i32::from(*damage))),
            _ => None,
        };
        Ok(Self { impact: Impact::read(play.action().script), cast, frames, links: play.links()?, height, damage })
    }
}

struct Library {
    clips: BTreeMap<u16, Motion>,
    attacks: [[u16; 5]; 2],
    directional: Directional,
    idle: u16,
}
impl Library {
    fn load(root: &Path, id: u16, tables: &[u8], shared: &Moves<'_>, skeleton: Option<&Dimensions>) -> Result<Self> {
        let part = |i, j| kumite_fs::read(&root.join(format!("parts/{i:04}_{j:03}.bin")));
        let (commands, dir, tracks) = (part(id, 0)?, part(id, 1)?, part(id, 2)?);
        let attacks = Attacks::read(&commands)?;
        let bank = Moves::read(&dir, &tracks, tables)?;
        ensure!(commands.len() >= 2, "Missing Tobal 2 stance");
        let idle = u16::from_le_bytes([commands[0], commands[1]]);
        let mut rows = [[0; 5]; 2];
        let mut pending = vec![idle];
        for (set, row) in rows.iter_mut().enumerate() {
            for (n, item) in row.iter_mut().enumerate() {
                *item = attacks.action(set, n, 0).context("Missing opening attack")?;
                pending.push(*item);
            }
        }
        let mut clips = BTreeMap::new();
        let extra = if id >= 677 { Some((part(908, 1)?, part(908, 2)?)) } else { None };
        let monsters = extra.as_ref().map(|(d, t)| Moves::read(d, t, tables)).transpose()?;
        let directional = Directional::read(&commands);
        for &key in directional.0.iter().flatten() {
            if bank.ids().contains(&key) || shared.ids().contains(&key) || monsters.as_ref().is_some_and(|m| m.ids().contains(&key)) {
                pending.push(key);
            }
        }
        while let Some(key) = pending.pop() {
            if clips.contains_key(&key) {
                continue;
            }
            let source = if bank.ids().contains(&key) { &bank } else { monsters.as_ref().filter(|bank| bank.ids().contains(&key)).unwrap_or(shared) };
            let clip = Motion::read(source, key, skeleton).with_context(|| format!("bank {id} action {key:#x}"))?;
            for slot in [0, 1, 2, 3, 4, 60, 61, 62, 63, 70, 71, 72] {
                if let Some(next) = clip.links.target(slot).filter(|k| bank.ids().contains(k)) {
                    let p = bank.select(next)?;
                    if matches!(p.action().script, [4, ..]) || matches!(slot, 3 | 4 | 60) {
                        pending.push(next)
                    }
                }
            }
            clips.insert(key, clip);
        }
        for key in [4, 6, 7, 8, 9, 11, 12, 13, 14, 15, 16, 58, 61, 264, 265] {
            clips.insert(key, Motion::read(shared, key, skeleton)?);
        }
        Ok(Self { idle, attacks: rows, directional, clips })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Walk,
    Guard,
    Strike,
    Hit,
    Down,
    Falling,
}
#[derive(Clone)]
pub struct Fighter {
    pub pos: Vec2,
    pub pick: Pick,
    pub model: usize,
    pub name: String,
    contacts: Option<std::sync::Arc<Contacts>>,
    pub face: Vec2,
    pub pose: Pose,
    pub hp: i32,
    pub state: State,
    pub id: u16,
    pub frame: usize,
    pub stun: u8,
    fall_ticks: u16,
    pub low: bool,
    side: f32,
    prev: u8,
    history: History,
    connected: bool,
    blend: u8,
    source: Pose,
    queued: Option<(u16, usize)>,
    library: std::sync::Arc<Library>,
}
impl Fighter {
    fn new(lib: Library, i: usize, pick: Pick) -> Self {
        let mut pose = lib.clips[&lib.idle].frames[0];
        pose.center();
        Self {
            pos: START[i],
            model: 0,
            name: String::new(),
            contacts: None,
            pick,
            face: -START[i].normalize(),
            pose,
            hp: HEALTH,
            state: State::Idle,
            id: lib.idle,
            frame: 0,
            side: if i == 0 { 1. } else { -1. },
            prev: 0,
            history: History::default(),
            connected: false,
            low: false,
            stun: 0,
            fall_ticks: 0,
            blend: 0,
            source: pose,
            queued: None,
            library: lib.into(),
        }
    }
    /// Loop the selected fighter's stance without running a round clock.
    pub fn preview(&mut self, tick: u32) {
        let idle = &self.library.clips[&self.library.idle].frames;
        self.pose = idle[tick as usize % idle.len()];
        self.pose.center();
    }
    /// Use the current actor's stride while the floor supplies translation.
    pub fn explore(&mut self, face: Vec2, walking: bool, tick: u32) {
        self.pos = Vec2::ZERO;
        self.face = face.try_normalize().unwrap_or(Vec2::NEG_Y);
        if walking && let Some(stride) = self.library.clips.get(&STRIDE[0]) {
            self.pose = stride.frames[tick as usize % stride.frames.len()];
            self.pose.center();
        } else {
            self.preview(tick);
        }
    }
    fn begin(&mut self, id: u16, state: State) {
        self.source = self.pose;
        self.blend = if state == State::Hit { 2 } else { 4 };
        self.state = state;
        self.id = id;
        self.frame = 0;
        self.connected = false;
        self.queued = None;
    }
    fn radius(&self) -> f32 {
        if self.contacts.is_none() {
            return 395.;
        }
        // Base spacing on the neutral root so attacks and crouches never
        // change separation mid-move. Low creatures can get closer.
        (self.library.clips[&self.library.idle].frames[0].points[0].y * 0.39).clamp(240., 395.)
    }
    fn scale(&self) -> f32 {
        SCALE.get(self.pick.slot).copied().unwrap_or(1.)
    }
    pub fn target(&self, n: usize) -> Vec3 {
        let p = self.pose.points[n] * self.scale();
        let v = self.pos + self.face.perp() * p.x - self.face * p.z;
        Vec3::new(v.x, p.y, v.y)
    }
    fn advance(&mut self, p: Pad, other: Vec2) {
        self.history.record(p, self.side < 0.);
        let press = p.buttons & !self.prev;
        self.prev = p.buttons;
        let dir = (other - self.pos).normalize_or_zero();
        let attack = if press & 2 != 0 {
            Some((0, 0))
        } else if press & 1 != 0 {
            Some((1, 2))
        } else if press & 4 != 0 {
            Some((2, 3))
        } else {
            None
        };
        let motion = &self.library.clips[&self.id];
        let last = self.frame >= motion.frames.len();
        if self.state == State::Strike {
            // A button tap can be buffered. A held command has to
            // remain down until its actual window opens.
            let frame = self.frame as u8;
            let pressed = attack.and_then(|(slot, _)| {
                let relative = if p.buttons & 8 != 0 { 61 + slot } else { slot };
                motion.links.follow_up(relative, frame).or_else(|| motion.links.follow_up(slot, frame))
            });
            let held = [(2, 70), (1, 71), (4, 72)].into_iter().find_map(|(button, slot)| {
                if p.buttons & button == 0 {
                    return None;
                }
                motion.links.follow_up(slot, frame).filter(|v| matches!(v, FollowUp::Start(_)))
            });
            let automatic = motion.links.follow_up(60, frame).filter(|v| matches!(v, FollowUp::Start(_)));
            let contact = self.queued.is_some_and(|(_, at)| at <= self.frame) && self.connected;
            if !contact {
                self.queued = match held.or(automatic).or(pressed) {
                    Some(FollowUp::Start(id)) => Some((id, self.frame)),
                    Some(FollowUp::Buffer { action, delay }) => Some((action, self.frame + delay.max(0) as usize)),
                    None => self.queued,
                }
                .filter(|(id, _)| self.library.clips.contains_key(id));
            }
            if let Some((id, _)) = self.queued.filter(|(_, n)| *n <= self.frame) {
                self.begin(id, State::Strike);
            } else if last || self.pose.phase == Phase::Complete {
                self.state = State::Idle
            }
        }
        if self.stun > 0 {
            self.stun -= 1;
        }
        if self.state == State::Hit && self.stun == 0 {
            self.state = State::Idle;
        }
        if matches!(self.state, State::Idle | State::Walk | State::Guard) {
            if dir.length_squared() > 0.5 {
                self.face = dir;
            }
            // The camera follows the line between the players. P1 stays
            // on the left even after walking around the back of the ring.
            let side = self.side;
            let forward = (i32::from(p.right) - i32::from(p.left)) as f32 * side;
            let lateral = (i32::from(p.down) - i32::from(p.up)) as f32 * side;
            self.low = p.down && p.buttons & 8 != 0;
            let (id, state) = if let Some((button, row)) = attack {
                let guarded = p.buttons & 8 != 0;
                let ordinary = self.library.attacks[usize::from(self.low)][row + usize::from(guarded && row != 2)];
                let action = if guarded {
                    ordinary
                } else {
                    self.history.row().map(|i| self.library.directional.0[i][usize::from(button)]).filter(|id| self.library.clips.contains_key(id)).unwrap_or(ordinary)
                };
                (action, State::Strike)
            } else if p.buttons & 8 != 0 {
                (if self.low { 61 } else { 58 }, State::Guard)
            } else if forward != 0. || lateral != 0. {
                let index = if forward > 0. {
                    0
                } else if forward < 0. {
                    1
                } else if lateral > 0. {
                    2
                } else {
                    3
                };
                let walk = WALK[index];
                let stride = STRIDE[index];
                let continuing = self.state == State::Walk && (self.id == stride || (self.id == walk && last));
                (if continuing { stride } else { walk }, State::Walk)
            } else {
                (self.library.idle, State::Idle)
            };
            if id != self.id || state != self.state || last {
                self.begin(id, state)
            }
        }
        let motion = &self.library.clips[&self.id];
        let now = self.frame.min(motion.frames.len() - 1);
        let mut pose = motion.frames[now];
        let root = pose.points[0];
        if matches!(self.state, State::Walk | State::Strike | State::Falling) && self.frame < motion.frames.len() {
            let previous = motion.frames[now.saturating_sub(1)].points[0];
            let delta = root - previous;
            self.pos += self.face.perp() * delta.x - self.face * delta.z;
        }
        pose.center();
        if self.state == State::Falling && last {
            // After the authored drop the PS1 holds the final pose while
            // gravity moves the entire body down to the lower plane.
            self.fall_ticks = self.fall_ticks.saturating_add(1);
            let t = f32::from(self.fall_ticks);
            let drop = (t * (218. + 5.25 * t)).min(5000.);
            for v in &mut pose.points {
                v.y -= drop;
            }
        }
        self.pose = if self.blend > 0 {
            self.blend -= 1;
            self.source.mix(&pose, 1. - f32::from(self.blend) * 0.25)
        } else {
            pose
        };
        self.frame = now + 1;
    }
    fn connect(&mut self, guarded: bool) {
        let motion = &self.library.clips[&self.id];
        self.connected = true;
        if let Some(id) = motion.links.target(if guarded { 3 } else { 4 }).filter(|k| self.library.clips.contains_key(k)) {
            self.queued = Some((id, self.frame));
        }
    }
    fn tips(&self) -> Vec<Vec3> {
        let mut tips = [4, 5, 1, 2].map(|i| self.target(i)).to_vec();
        if let Some(h) = &self.contacts {
            let joints = super::rig::solve(self, &h.dimensions);
            tips.extend(h.points.iter().map(|&(i, v)| joints[i].transform_point3(v)));
        }
        tips.retain(|p| (Vec2::new(p.x, p.z) - self.pos).dot(self.face) >= 290.);
        tips
    }
    fn hit(&self, enemy: &Self) -> Option<(i32, Vec3, bool)> {
        if self.state != State::Strike || self.connected || self.pose.phase != Phase::Active || enemy.state == State::Down {
            return None;
        }
        let move_data = &self.library.clips[&self.id];
        if move_data.damage == 0 {
            return None;
        }
        let root = enemy.target(0);
        let neck = enemy.target(3);
        let capsules = [(root, neck + Vec3::Y * 260., 345.), (enemy.target(1), root, 270.), (enemy.target(2), root, 270.)];
        // Some Quest attacks use a snout, wing or mechanical implement.
        // Query the posed surface only on active frames. Use the same
        // transforms as the renderer, including the current orientation.
        for tip in self.tips() {
            for (a, b, r) in capsules {
                let ab = b - a;
                let t = ((tip - a).dot(ab) / ab.length_squared().max(1.)).clamp(0., 1.);
                if (a + ab * t).distance(tip) < r {
                    let blocked = enemy.state == State::Guard && (enemy.low == (move_data.height == 2));
                    return Some((move_data.damage, tip, blocked));
                }
            }
        }
        None
    }
}

#[derive(Clone, Copy)]
pub struct Projectile {
    pub pos: Vec3,
    velocity: Vec3,
    damage: i32,
    life: u8,
    pub stone: bool,
}
impl Projectile {
    fn cast(caster: &Fighter, damage: i32) -> Self {
        let dir = Vec3::new(caster.face.x, 0., caster.face.y);
        let pos = caster.target(0) + dir * 300.;
        Self { pos, velocity: dir * 128., damage, life: 92, stone: false }
    }
    fn step(&mut self, opponent: &Fighter) -> Option<(i32, Vec3, bool)> {
        self.pos += self.velocity;
        self.life = self.life.saturating_sub(1);
        let center = opponent.target(0);
        let gap = self.pos - center;
        if opponent.state != State::Down && gap.y.abs() < 720. && gap.x * gap.x + gap.z * gap.z < 390. * 390. {
            self.life = 0;
            return Some((self.damage, self.pos, opponent.state == State::Guard));
        }
        None
    }
}

pub struct Fight {
    pub projectiles: [Option<Projectile>; 2],
    pub players: [Fighter; 2],
    pub ticks: u32,
    /// Zero disables timeout.
    pub limit: u32,
    pub training: bool,
    pub wins: [u8; 2],
    pub sets: u8,
    pub capture_hp: Option<i32>,
    reactions: Option<Reactions>,

    pub ended: u16,
    pub winner: Option<usize>,
    pub flash: Option<(Vec3, bool, u8)>,
    pub ring_out: bool,
    pub hits: [u16; 2],
    pub damage: [i32; 2],
    pub quest: Option<super::quest::items::Pack>,
}
impl Fight {
    pub fn load(root: &Path) -> Result<Self> {
        Self::matchup(root, DEFAULT_MATCH)
    }
    pub fn matchup(root: &Path, picks: [Pick; 2]) -> Result<Self> {
        let entries = catalog(root)?;
        let tables = kumite_fs::read(&root.join("parts/actions.bin"))?;
        let shared_dir = kumite_fs::read(&root.join("parts/0004_001.bin"))?;
        let shared_tracks = kumite_fs::read(&root.join("parts/0004_002.bin"))?;
        let shared = Moves::read(&shared_dir, &shared_tracks, &tables)?;
        let fighter = |i: usize| -> Result<Fighter> {
            let pick = picks[i];
            let entry = entries.get(pick.slot).context("Invalid fighter slot")?;
            let model = entry.models[usize::from(pick.alternate)];
            let contacts = if pick.slot >= QUEST_START { Some(Contacts::read(root, model)?) } else { None };
            let library = Library::load(root, entry.bank, &tables, &shared, contacts.as_ref().map(|h| &h.dimensions)).with_context(|| entry.name.clone())?;
            let mut f = Fighter::new(library, i, pick);
            f.name = entry.name.clone();
            f.model = model;
            f.contacts = contacts.map(Into::into);
            Ok(f)
        };
        let mut f = Self::new([fighter(0)?, fighter(1)?]);
        let path = root.join(reaction::FILE);
        if tables.len() == ok_tobal2_converter::action::TABLE_SIZE && kumite_fs::exists(&path) {
            let table = Reactions::read(&kumite_fs::read(&path)?)?;
            // Only decode the responses the other fighter can actually call.
            for side in 0..2 {
                let rows = f.players[1 - side].library.clips.values().filter(|m| m.damage > 0).flat_map(|m| m.impact.rows).collect::<std::collections::BTreeSet<_>>();
                let defender = &mut f.players[side];
                let skeleton = defender.contacts.as_ref().map(|h| &h.dimensions);
                for row in rows {
                    for low in [false, true] {
                        for quadrant in 0..4 {
                            if let Some(id) = table.action(row, low, quadrant)
                                && let std::collections::btree_map::Entry::Vacant(entry) = std::sync::Arc::get_mut(&mut defender.library).context("reaction table already shared")?.clips.entry(id)
                            {
                                entry.insert(Motion::read(&shared, id, skeleton)?);
                            }
                        }
                    }
                }
            }
            f.reactions = Some(table);
        }
        Ok(f)
    }
    fn new(players: [Fighter; 2]) -> Self {
        Self {
            players,
            projectiles: [None; 2],
            ticks: 0,
            limit: 3600,
            training: false,
            wins: [0; 2],
            sets: 2,
            capture_hp: None,
            reactions: None,
            ended: 0,
            winner: None,
            flash: None,
            ring_out: false,
            hits: [0, 0],
            damage: [0, 0],
            quest: None,
        }
    }
    pub fn timed_out(&self) -> bool {
        self.limit != 0 && self.ticks >= self.limit
    }
    pub fn cpu(&self, i: usize) -> Pad {
        self.cpu_level(i, 1)
    }
    pub fn cpu_level(&self, i: usize, level: usize) -> Pad {
        Self::think(&self.players[i], &self.players[1 - i], i, self.ticks, self.hits[i], level)
    }
    fn think(a: &Fighter, b: &Fighter, i: usize, ticks: u32, hits: u16, level: usize) -> Pad {
        let rank = level.min(2);
        let gap = (a.pos - b.pos).length();
        let mut pad = Pad::default();
        // Different fighters have different recoveries. A fixed repeating
        // sequence can line up with recovery and request the same opener
        // indefinitely. Vary decisions with the fighter and match state.
        let seed = ticks / 6 + i as u32 * 19 + a.pick.slot as u32 * 11 + u32::from(hits) * 23;
        let roll = (seed.wrapping_mul(0x9e37_79b9) ^ seed.wrapping_mul(0x85eb_ca6b).rotate_left(13)) % 100;
        let toward = |p: &mut Pad| {
            p.right = a.side > 0.;
            p.left = a.side < 0.;
        };
        if a.state == State::Strike {
            // Queue only a real follow-up inside this move's command window.
            if a.queued.is_none() && a.frame > 3 && ticks.is_multiple_of(5) && roll < [25, 68, 94][rank] {
                let links = &a.library.clips[&a.id].links;
                for j in 0..3 {
                    let slot = (roll as usize + j) % 3;
                    if links.follow_up(slot as u8, a.frame as u8).is_some() {
                        pad.buttons = [2, 1, 4][slot];
                        break;
                    }
                }
            }
        } else if b.state == State::Strike && b.frame < 16 && roll < [14, 39, 64][rank] {
            pad.buttons = 8;
            pad.down = b.library.clips[&b.id].height == 2;
        } else if gap > if a.contacts.is_some() { a.radius() + b.radius() + 64. } else { 1120. * a.scale().min(1.) } {
            toward(&mut pad);
        } else if ticks.is_multiple_of([13, 6, 4][rank]) {
            pad.buttons = match roll {
                0..=34 => 2,
                35..=72 => 1,
                _ => 4,
            };
            if (roll / 5) % 2 == 1 {
                toward(&mut pad);
            }
        }
        pad
    }
    fn quest_damage(stats: &mut super::quest::items::Pack, actor: &Fighter, offensive: bool, guard: bool, capture: bool, point: Vec3, mut damage: i32) -> i32 {
        if guard && !offensive {
            stats.gain(7, 5);
        }
        if !guard && !capture {
            if offensive {
                let part = [4, 5, 1, 2].into_iter().min_by(|&a, &b| actor.target(a).distance_squared(point).total_cmp(&actor.target(b).distance_squared(point))).unwrap_or(4);
                let limb = match part {
                    4 => 2,
                    5 => 3,
                    1 => 4,
                    _ => 5,
                };
                damage = (damage * stats.power(limb) / 100).max(1);
                stats.gain(limb, 8);
            } else {
                let limb = usize::from(point.y < actor.target(3).y * 0.8);
                damage = (damage * 100 / stats.defence(limb)).max(1);
                stats.gain(limb, 3);
            }
        }
        damage
    }
    pub fn throw_stone(&mut self) -> bool {
        if self.ended > 0 || self.players[0].state != State::Idle || self.projectiles[0].is_some() {
            return false;
        }
        let mut stone = Projectile::cast(&self.players[0], 9);
        stone.stone = true;
        let offset = self.players[1].target(0) - stone.pos;
        stone.velocity = offset.normalize_or_zero() * 128.;
        self.projectiles[0] = Some(stone);
        true
    }
    pub fn step(&mut self, pads: [Pad; 2]) {
        if let Some((p, b, life)) = self.flash {
            self.flash = (life > 1).then(|| (p, b, life - 1));
        }
        if self.ended > 0 {
            self.ended = self.ended.saturating_add(1);
            let pos = self.players.each_ref().map(|p| p.pos);
            for (i, p) in self.players.iter_mut().enumerate() {
                p.advance(Pad::default(), pos[1 - i]);
            }
            return;
        }
        self.ticks += 1;
        // Sample both sides before either player advances. A counter can
        // land on the very tick that would otherwise start active frames.
        let startup = self.players.each_ref().map(|p| p.state == State::Strike && p.pose.phase == Phase::Startup);
        let pos = self.players.each_ref().map(|p| p.pos);
        for i in 0..2 {
            self.players[i].advance(pads[i], pos[1 - i]);
        }
        let d = self.players[1].pos - self.players[0].pos;
        let normal = d.try_normalize().unwrap_or(Vec2::X);
        let push = (self.players[0].radius() + self.players[1].radius() - d.length()).max(0.) * 0.5;
        self.players[0].pos -= normal * push;
        self.players[1].pos += normal * push;
        let mut contacts = [self.players[0].hit(&self.players[1]), self.players[1].hit(&self.players[0])];
        let mut melee = contacts.map(|h| h.is_some());
        for (i, missile) in self.projectiles.iter_mut().enumerate() {
            let actor = &self.players[i];
            if actor.state == State::Strike
                && !actor.connected
                && missile.is_none()
                && let Some((at, damage)) = actor.library.clips[&actor.id].cast
                && actor.frame == at
            {
                *missile = Some(Projectile::cast(actor, damage));
            }
            if let Some(p) = missile {
                let hit = p.step(&self.players[1 - i]);
                if p.stone && matches!(hit, Some((_, _, false))) && self.players[1 - i].hp <= p.damage {
                    self.capture_hp = Some(self.players[1 - i].hp);
                }
                if hit.is_some() {
                    melee[i] = false;
                }
                contacts[i] = hit.or(contacts[i]);
                if p.life == 0 {
                    *missile = None;
                }
            }
        }
        // Resolve outgoing links before applying reactions. This also
        // keeps a simultaneous counter from depending on player order.
        let mut reactions = [None; 2];
        for (i, hit) in contacts.iter().enumerate() {
            if let Some((_, _, guard)) = *hit
                && melee[i]
            {
                let a = &self.players[i];
                let defender = &self.players[1 - i];
                let motion = &a.library.clips[&a.id];
                let impact = motion.impact;
                let row = impact.rows[usize::from(startup[1 - i])];
                let quadrant = impact.quadrant(a.face, defender.face);
                reactions[i] = self.reactions.as_ref().and_then(|t| t.action(row, defender.low, quadrant));
                self.players[i].connect(guard);
            }
        }
        for (i, hit) in contacts.into_iter().enumerate() {
            if let Some((damage, point, guard)) = hit {
                let forward = self.players[i].face;
                let mut damage = damage;
                if let Some(stats) = self.quest.as_mut() {
                    damage = Self::quest_damage(stats, &self.players[0], i == 0, guard, self.capture_hp.is_some(), point, damage);
                }
                let p = &mut self.players[1 - i];
                self.flash = Some((point, guard, 10));
                p.pos += forward * if guard { 110. } else { 270. };
                if !guard {
                    let damage = if melee[i] && startup[1 - i] { damage + damage / 2 } else { damage };
                    self.damage[i] = damage;
                    p.hp = (p.hp - damage).max(0);
                    let id = reactions[i].unwrap_or(58);
                    p.begin(id, State::Hit);
                    p.stun = if id == 58 { 14 } else { p.library.clips[&id].frames.len().min(255) as u8 };
                    self.hits[i] = self.hits[i].saturating_add(1);
                }
            }
        }
        for p in &mut self.players {
            if self.training {
                p.hp = HEALTH;
                p.pos = p.pos.clamp(Vec2::splat(-EDGE), Vec2::splat(EDGE));
            }
        }
        let outside = self.players.each_ref().map(|p| p.pos.abs().max_element() > EDGE);
        self.ring_out = outside.contains(&true);
        if self.ring_out || self.players.iter().any(|p| p.hp == 0) || self.timed_out() {
            let hp = self.players.each_ref().map(|p| p.hp);
            self.ended = 1;
            self.winner = if self.ring_out { (outside[0] != outside[1]).then_some(usize::from(outside[0])) } else { (hp[0] != hp[1]).then_some(usize::from(hp[1] > hp[0])) };
            for (p, fell) in self.players.iter_mut().zip(outside) {
                if fell {
                    let outward = p.pos.dot(p.face) > 0.;
                    p.begin(if outward { 265 } else { 264 }, State::Falling);
                } else if p.hp == 0 {
                    p.begin(4, State::Down)
                } else {
                    p.begin(p.library.idle, State::Idle)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // No disc files are needed to exercise the round state machine in CI.
    pub(super) fn battle() -> Result<Fight> {
        let fighter = |side| -> Result<Fighter> {
            let mut clips = BTreeMap::new();
            let mut points = [Vec3::Y * 1100.; 6];
            points[3] = Vec3::Y * 1500.;
            points[4].z = -770.;
            for id in [1, 4, 8, 9, 11, 12, 13, 14, 15, 16, 58, 61, 264, 265, 100] {
                let phase = if id == 100 { Phase::Active } else { Phase::Unphased };
                let pose = Pose { points, angles: [Vec3::ZERO; 14], phase };
                clips.insert(id, Motion { impact: Impact::default(), cast: None, frames: vec![pose; 4], links: Links::read(&[], 4)?, damage: 12, height: 0 });
            }
            let mut f = Fighter::new(Library { clips, idle: 1, directional: Directional::default(), attacks: [[100; 5]; 2] }, side, DEFAULT_MATCH[side]);
            f.pos *= 0.45;
            Ok(f)
        };
        Ok(Fight::new([fighter(0)?, fighter(1)?]))
    }

    #[test]
    fn a_single_press_hits_once_and_guard_stops_damage() -> Result<()> {
        let punch = Pad { buttons: 2, ..Default::default() };
        for blocked in [true, false] {
            let mut f = battle()?;
            let guard = Pad { buttons: if blocked { 8 } else { 0 }, ..Default::default() };
            for _ in 0..24 {
                f.step([punch, guard]);
            }
            assert_eq!(f.hits, [u16::from(!blocked), 0]);
            assert_eq!(f.players[1].hp, if blocked { HEALTH } else { HEALTH - 12 });
        }
        Ok(())
    }
    #[test]
    fn counter_damage_is_rounded_down_and_a_landed_hit_advances() -> Result<()> {
        let mut f = battle()?;
        std::sync::Arc::get_mut(&mut f.players[0].library).unwrap().clips.get_mut(&100).unwrap().damage = 15;
        f.players[1].begin(100, State::Strike);
        f.players[1].pose.phase = Phase::Startup;
        std::sync::Arc::get_mut(&mut f.players[1].library).unwrap().clips.get_mut(&100).unwrap().frames[0].phase = Phase::Startup;
        f.step([Pad { buttons: 2, ..Default::default() }, Pad::default()]);
        assert_eq!(f.players[1].hp, HEALTH - 22);
        f.step([Pad::default(); 2]);
        assert_eq!((f.players[0].frame, f.ticks), (2, 2));
        Ok(())
    }
    #[test]
    #[ignore = "needs OK_TOBAL2_EXPORT"]
    fn disc_reactions_depend_on_strike_and_angle() -> Result<()> {
        let f = exported()?;
        let table = f.reactions.as_ref().context("refresh your Tobal 2 export")?;
        for (id, reaction) in [(1027, 195), (1112, 126), (1033, 134), (1096, 419), (1031, 36), (1037, 418)] {
            let impact = f.players[0].library.clips[&id].impact;
            assert_eq!(table.action(impact.rows[0], false, impact.quadrant(Vec2::X, Vec2::NEG_X)), Some(reaction));
            assert!(f.players[1].library.clips.contains_key(&reaction));
        }
        Ok(())
    }
    #[test]
    fn trades_timeout_and_ring_out_end_once() -> Result<()> {
        let mut f = battle()?;
        for p in &mut f.players {
            p.hp = 10;
        }
        f.step([Pad { buttons: 2, ..Default::default() }; 2]);
        assert_eq!(f.hits, [1, 1]);
        assert_eq!(f.winner, None);
        assert!(f.ended > 0);
        let mut f = battle()?;
        f.ticks = 3599;
        f.players[0].hp = 70;
        for _ in 0..3 {
            f.step([Pad::default(); 2]);
        }
        assert_eq!((f.winner, f.ticks, f.ended), (Some(1), 3600, 3));
        let mut f = battle()?;
        f.players[1].pos.y = EDGE + 1.;
        f.step([Pad::default(); 2]);
        assert!(f.ring_out);
        assert_eq!(f.players[1].hp, HEALTH);
        assert_eq!(f.winner, Some(0));
        for _ in 0..32 {
            f.step([Pad::default(); 2]);
        }
        assert!(f.players[1].target(0).y < 0.);
        assert_eq!(f.players[1].hp, HEALTH);
        assert_eq!(f.winner, Some(0));
        Ok(())
    }
    #[test]
    fn controls_follow_a_rotated_camera() -> Result<()> {
        let mut f = battle()?;
        f.players[0].pos = Vec2::X * 1000.;
        f.players[1].pos = Vec2::NEG_X * 1000.;
        f.step([f.cpu(0), f.cpu(1)]);
        assert_eq!(f.players.each_ref().map(|p| p.id), [8, 8]);
        Ok(())
    }

    fn exported() -> Result<Fight> {
        Fight::load(Path::new(&std::env::var_os("OK_TOBAL2_EXPORT").context("set OK_TOBAL2_EXPORT")?))
    }

    #[test]
    #[ignore = "needs OK_TOBAL2_EXPORT"]
    fn local_controls_against_export() -> Result<()> {
        let mut fight = exported()?;
        let neutral = Pad::default();
        let close = [Pad { right: true, ..neutral }, Pad { left: true, ..neutral }];
        for _ in 0..24 {
            fight.step(close);
        }
        let [a, b] = fight.players.each_ref().map(|p| p.pos);
        assert!(a.x > START[0].x && b.x < START[1].x && a.distance(b) >= 789.);
        for side in 0..2 {
            for guard in [false, true] {
                let mut fight = exported()?;
                for _ in 0..22 {
                    fight.step(close);
                }
                let mut input = [neutral; 2];
                input[side].buttons = 2;
                if guard {
                    input[1 - side].buttons = 8;
                }
                fight.step(input);
                input[side] = neutral;
                assert_eq!(fight.players[side].id, [0x403, 0x812][side]);
                let active = [11, 10][side];
                for _ in 1..active - 1 {
                    fight.step(input);
                }
                assert_eq!(fight.hits, [0, 0]);
                fight.step(input);
                assert_eq!(fight.players[side].pose.phase, Phase::Active);
                for _ in 0..20 {
                    fight.step(input);
                }
                assert_eq!(fight.hits[side], u16::from(!guard), "side {side}, guard {guard}");
                assert_eq!(fight.players[1 - side].hp == HEALTH, guard);
            }
        }
        Ok(())
    }

    #[test]
    #[ignore = "needs OK_TOBAL2_EXPORT"]
    fn directional_openers_and_long_steps_match_both_ps1_pads() -> Result<()> {
        let mut f = exported()?;
        let neutral = Pad::default();
        let forward = [Pad { right: true, ..neutral }, Pad { left: true, ..neutral }];
        let back = [forward[1], forward[0]];
        for (dirs, buttons, ids) in [
            ([neutral; 2], 1, [1112, 2200]),
            (forward, 1, [1077, 2072]),
            (forward, 2, [1027, 2077]),
            (forward, 4, [1096, 2131]),
            (back, 1, [1091, 2053]),
            (back, 2, [1103, 2136]),
            (back, 4, [1109, 2057]),
            ([neutral; 2], 10, [1031, 2058]),
            ([neutral; 2], 12, [1037, 2155]),
        ] {
            let mut round = exported()?;
            round.step(dirs.map(|pad| Pad { buttons, ..pad }));
            assert_eq!(round.players.each_ref().map(|p| p.id), ids);
        }
        for _ in 0..20 {
            f.step([forward[0]; 2]);
        }
        assert_eq!(f.players.each_ref().map(|p| p.id), [8, 9]);
        f.step([forward[0]; 2]);
        assert_eq!(f.players.each_ref().map(|p| p.id), [14, 13]);
        Ok(())
    }

    #[test]
    #[ignore = "needs OK_TOBAL2_EXPORT"]
    fn cpu_can_end_round() -> Result<()> {
        let mut fight = exported()?;
        for _ in 0..3600 {
            fight.step([Pad::default(), fight.cpu(1)]);
            if fight.ended > 0 {
                break;
            }
        }
        assert!(fight.hits[1] > 0);
        assert_eq!(fight.players[0].hp, 0);
        assert_eq!(fight.winner, Some(1));
        Ok(())
    }
}

#[cfg(test)]
mod roster_tests {
    use super::*;
    #[test]
    #[ignore = "needs OK_TOBAL2_EXPORT"]
    fn every_installed_fighter_can_land_hits_from_either_side() -> Result<()> {
        let path = std::env::var_os("OK_TOBAL2_EXPORT").context("set OK_TOBAL2_EXPORT")?;
        let root = Path::new(&path);
        for (slot, entry) in catalog(root)?.iter().enumerate() {
            for side in 0..2 {
                let mut picks = [Pick::default(); 2];
                picks[side] = Pick::first(slot);
                let mut f = Fight::matchup(root, picks)?;
                assert_eq!(f.players[side].name, entry.name);
                for _ in 0..3600 {
                    let mut input = [Pad::default(); 2];
                    input[side] = f.cpu(side);
                    f.step(input);
                    if f.ended != 0 {
                        break;
                    }
                }
                assert!(f.ticks <= 3600);
                if slot < STARTERS.len() {
                    assert_eq!(f.winner, Some(side), "{} side {side}", entry.name);
                }
                assert!(f.hits[side] > 0 && f.ended != 0, "{} side {side}", entry.name);
            }
        }
        Ok(())
    }
}
