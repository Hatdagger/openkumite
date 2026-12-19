//! One Soulcalibur controller for the shared match, in metres (the game's unit is about one). A small native
//! state machine over the fighter's motions; what each motion is for comes from its move table.
use super::{
    borrow::{mix, Lenders},
    moves::{Hit, Strike},
    Fighter,
};
use crate::crossover::Phase as Round;
use anyhow::{Context, Result};
use glam::{Mat4, Vec3};
use kumite_sim::{
    crossover::{Attack, Contact, Level, Sweep, View},
    input::Pad,
};
use ok_soulcalibur_dc_converter::motion::Frame;
use std::{path::Path, sync::Arc};

/// Life in the shared basis points.
pub const HEALTH: i32 = 10000;
/// Walking speed, metres a frame, for a walk motion that carries no travel of its own.
const WALK: f32 = 0.025;
/// Bone indices of the driven skeleton used for the body and head volumes (hips, chest, head).
const HIPS: usize = 0;
const CHEST: usize = 1;
const HEAD: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Stand,
    Walk(f32),
    Guard,
    Strike(usize),
    Hit(u32),
}

#[derive(Clone)]
pub struct Guest {
    pub fighter: Arc<Fighter>,
    pub at: Vec3,
    pub y: f32,
    /// facing, radians about +Y (0 faces +Z)
    pub yaw: f32,
    pub state: State,
    /// the motion playing and its frame
    pub motion: usize,
    pub frame: u32,
    pub health: i32,
    pub connected: bool,
    previous: Vec<Vec3>,
    pub tick: u32,
    /// for a fighter who borrows its moves each round (Edge Master, Inferno): whom from
    lenders: Option<Arc<Lenders>>,
    /// the lenders drawn so far, oldest first
    pub picks: Vec<usize>,
    /// whether the next round needs a new lender (it has fought since the last draw)
    due: bool,
    /// the strings followed from the strike that started this one (indexes into each strike's `next`)
    pub chain: Vec<usize>,
    /// a string's next strike, pressed during this one: it starts when this one's last hit is over
    pub queued: Option<usize>,
    /// the buttons held last step (a string takes fresh presses only)
    pub held: u8,
}

impl Guest {
    pub fn load(root: &Path, group: usize) -> Result<Self> {
        let human = kumite_fs::read(&root.join(super::DIR).join("HUMAN.DAT")).context("Missing Soulcalibur HUMAN.DAT")?;
        let lenders = Lenders::load(root, &human, group)?.map(Arc::new);
        let fighter = match &lenders {
            // (a stand-in until the first round's draw, which knows the side)
            Some(l) => l.fighter(l.pick(&[], group as u64), Some(&human)).with_context(|| format!("Soulcalibur fighter {group}: no lender reads"))?,
            None => Arc::new(Fighter::load_in(root, &human, group, group)?),
        };
        let stance = fighter.moves.stance;
        let mut g = Self {
            fighter,
            at: Vec3::ZERO,
            y: 0.,
            yaw: 0.,
            state: State::Stand,
            motion: stance,
            frame: 0,
            health: HEALTH,
            connected: false,
            previous: Vec::new(),
            tick: 0,
            chain: Vec::new(),
            queued: None,
            held: 0,
            lenders,
            picks: Vec::new(),
            due: true,
        };
        g.previous = g.points();
        Ok(g)
    }
    /// A borrowing fighter's lender for the round about to start: drawn when it has fought since the last draw
    /// (several resets before the first round keep one draw). The seed takes in the side (the spawn) and how long
    /// the last round lasted, so the draws differ between sides and rounds but are the same on every machine.
    fn draw(&mut self, at: Vec3) {
        let Some(l) = self.lenders.clone().filter(|_| self.due) else { return };
        let seed = [self.fighter.group as u64, self.picks.len() as u64, at.x.to_bits().into(), at.z.to_bits().into(), self.tick.into()].into_iter().fold(0x5c1e_d6e0_u64, |h, v| mix(h ^ v));
        let lender = l.pick(&self.picks, seed);
        if let Some(f) = l.fighter(lender, None) {
            self.fighter = f;
            self.frame = 0;
            self.picks.push(lender);
            if self.picks.len() > 32 {
                self.picks.remove(0);
            }
        }
        self.due = false;
    }
    pub fn position(&self) -> Vec3 {
        self.at + Vec3::Y * self.y
    }
    pub fn shift(&mut self, d: Vec3) {
        self.at += d.with_y(0.);
        self.y += d.y;
    }
    fn forward(&self) -> Vec3 {
        Vec3::new(self.yaw.sin(), 0., self.yaw.cos())
    }
    pub fn pose(&mut self, at: Vec3, forward: Vec3, _winner: bool) {
        self.at = at.with_y(0.);
        self.y = at.y;
        let f = forward.with_y(0.).normalize_or(Vec3::Z);
        self.yaw = f.x.atan2(f.z);
        self.previous = self.points();
    }
    pub fn reset(&mut self, at: Vec3, other: Vec3) {
        self.draw(at);
        self.health = HEALTH;
        self.tick = 0;
        self.play(self.fighter.moves.stance, State::Stand);
        self.pose(at, other - at, false);
    }
    fn play(&mut self, motion: usize, state: State) {
        if self.motion != motion || state != self.state {
            self.frame = 0;
        }
        if !matches!(state, State::Strike(_)) {
            self.chain.clear();
            self.queued = None;
        }
        self.motion = motion;
        self.state = state;
        self.connected = false;
    }
    fn frames(&self) -> u32 {
        self.fighter.motion(self.motion).map_or(1, |m| m.frames.len().max(1) as u32)
    }
    fn frame_at(&self, n: u32) -> Option<&Frame> {
        self.fighter.motion(self.motion).and_then(|m| m.frames.get((n as usize).min(m.frames.len().saturating_sub(1))))
    }
    /// How far the motion's root travels along the ground from frame `n - 1` to frame `n`, in the fighter's own
    /// axes. While walking that travel moves `at` instead, so the body stays over it.
    fn travel(&self, n: u32) -> Vec3 {
        match (n.checked_sub(1).and_then(|p| self.frame_at(p)), self.frame_at(n)) {
            (Some(a), Some(b)) if n < self.frames() => (Vec3::from_array(b.root) - Vec3::from_array(a.root)).with_y(0.),
            _ => Vec3::ZERO,
        }
    }
    /// The frame posing it now (`None`: its rest pose).
    pub fn frame(&self) -> Option<&Frame> {
        self.frame_at(self.frame)
    }
    /// The bones' world matrices now.
    pub fn matrices(&self) -> Vec<Mat4> {
        let Some(frame) = self.frame_at(self.frame) else {
            return self.fighter.rig.pose(None, self.position(), self.yaw);
        };
        if matches!(self.state, State::Walk(_)) {
            // the walk's travel is in `at`: keep the root over the first frame's spot, at this frame's height
            let mut f = frame.clone();
            if let Some(first) = self.frame_at(0) {
                f.root = [first.root[0], frame.root[1], first.root[2]];
            }
            return self.fighter.rig.pose(Some(&f), self.position(), self.yaw);
        }
        self.fighter.rig.pose(Some(frame), self.position(), self.yaw)
    }
    /// Skinning matrices now.
    pub fn skin(&self) -> Vec<Mat4> {
        self.fighter.rig.skin(&self.matrices())
    }
    fn points(&self) -> Vec<Vec3> {
        self.matrices().iter().map(|m| m.w_axis.truncate()).collect()
    }
    fn strike(&self) -> Option<&Strike> {
        match self.state {
            State::Strike(i) => self.chain.iter().try_fold(self.fighter.moves.strikes.get(i)?, |s, &k| s.next.get(k)),
            _ => None,
        }
    }
    pub fn step(&mut self, pad: Pad, other: &View, axis: Vec3, phase: Round) {
        self.tick = self.tick.wrapping_add(1);
        self.previous = self.points();
        let moves = self.fighter.moves.clone();
        if matches!(phase, Round::Intro | Round::Ready | Round::Result | Round::Over) {
            self.play(moves.stance, State::Stand);
            self.frame = (self.frame + 1) % self.frames();
            return;
        }
        self.due = true;
        // face the opponent while free
        let to = (other.position - self.position()).with_y(0.);
        let free = matches!(self.state, State::Stand | State::Walk(_) | State::Guard);
        if free && to.length_squared() > 1e-6 {
            self.yaw = to.x.atan2(to.z);
        }
        self.frame += 1;
        // each hit of a multi-hit strike can land once
        if self.strike().is_some_and(|s| s.hits().skip(1).any(|h| h.live[0] == self.frame)) {
            self.connected = false;
        }
        let pressed = pad.buttons & !self.held & 0b0111;
        self.held = pad.buttons;
        // a string: a fresh press during a strike picks its follow-up, which starts once this strike's hits are over
        let string = self.strike().map(|s| {
            let pick = (pressed != 0).then(|| super::moves::pick(&s.next, pressed)).flatten().and_then(|n| s.next.iter().position(|x| x == n));
            (pick, s.hits().map(|h| h.live[1]).max().unwrap_or(0), s.next.iter().map(|n| n.motion).collect::<Vec<_>>())
        });
        if let Some((pick, over, motions)) = string {
            if pick.is_some() {
                self.queued = pick;
            }
            if let Some(k) = self.queued.filter(|_| self.frame > over && self.health > 0) {
                let motion = motions[k];
                self.queued = None;
                self.chain.push(k);
                self.motion = motion;
                self.frame = 0;
                self.connected = false;
                return;
            }
        }
        let done = self.frame >= self.frames();
        match self.state {
            State::Strike(_) | State::Hit(_) if !done => {
                if let State::Hit(n) = self.state {
                    self.state = State::Hit(n.saturating_sub(1));
                }
                return;
            }
            _ => {}
        }
        if self.health == 0 {
            if let Some(d) = moves.down {
                self.play(d, State::Hit(u32::MAX));
            }
            self.frame = self.frame.min(self.frames().saturating_sub(1));
            return;
        }
        // input, sides by the screen axis
        let right = axis.with_y(0.).normalize_or(Vec3::X);
        let toward = if to.dot(right) >= 0. { pad.right } else { pad.left };
        let away = if to.dot(right) >= 0. { pad.left } else { pad.right };
        let buttons = pad.buttons;
        if let Some(i) = moves.strike(buttons & 0b0111).and_then(|s| moves.strikes.iter().position(|x| x == s)) {
            self.chain.clear();
            self.queued = None;
            self.play(moves.strikes[i].motion, State::Strike(i));
        } else if buttons & super::moves::GUARD != 0 {
            self.play(moves.guard.unwrap_or(moves.stance), State::Guard);
        } else if toward || away {
            let dir = if toward { 1. } else { -1. };
            let walk = if toward { moves.walk_forward } else { moves.walk_back };
            self.play(walk.unwrap_or(moves.stance), State::Walk(dir));
            if self.frame >= self.frames() {
                self.frame = 0;
            }
            let carried = walk.is_some()
                && (Vec3::from_array(self.frame_at(self.frames() - 1).map_or([0.; 3], |f| f.root)) - Vec3::from_array(self.frame_at(0).map_or([0.; 3], |f| f.root))).with_y(0.).length() > 0.01;
            self.at += if carried { Mat4::from_rotation_y(self.yaw).transform_vector3(self.travel(self.frame)) } else { self.forward() * WALK * dir };
        } else {
            self.play(moves.stance, State::Stand);
        }
        if self.frame >= self.frames() {
            self.frame = 0;
        }
    }
    pub fn body(&self) -> Vec<Sweep> {
        let p = self.position() + Vec3::Y * 0.9;
        vec![Sweep { from: p, to: p, radius: 0.3 }]
    }
    pub fn free(&self) -> bool {
        matches!(self.state, State::Stand | State::Walk(_) | State::Guard)
    }
    pub fn view(&self) -> View {
        let pts = self.points();
        let get = |i: usize| pts.get(i).copied().unwrap_or(self.position());
        let prev = |i: usize| self.previous.get(i).copied().unwrap_or(get(i));
        let mut hurt = Vec::new();
        for (a, b, r) in [(HIPS, CHEST, 0.26), (CHEST, HEAD, 0.2)] {
            hurt.extend(Sweep { from: prev(a), to: get(a), radius: r }.along(Sweep { from: prev(b), to: get(b), radius: r }));
        }
        let head = get(HEAD);
        hurt.push(Sweep { from: head, to: head, radius: 0.15 });
        let attack = self.live_hit().filter(|_| !self.connected).map(|h| {
            let tip = get(h.bone);
            self.attack(&h, vec![Sweep { from: prev(h.bone), to: tip, radius: 0.12 }])
        });
        View {
            position: self.position(),
            forward: self.forward(),
            health: self.health,
            guard: self.state == State::Guard,
            down: self.health == 0,
            attacking: matches!(self.state, State::Strike(_)),
            hurt,
            attack,
            head: Some(head),
            ..Default::default()
        }
    }
    /// The strike's hit that can land on this frame, if any.
    fn live_hit(&self) -> Option<Hit> {
        self.strike()?.hits().find(|h| (h.live[0]..=h.live[1]).contains(&self.frame))
    }
    fn attack(&self, s: &Hit, volumes: Vec<Sweep>) -> Attack {
        let damage = (s.damage * HEALTH / 240).max(1);
        Attack {
            name: self.motion(),
            level: match s.level.as_str() {
                "high" => Level::High,
                "low" => Level::Low,
                _ => Level::Mid,
            },
            damage,
            native_damage: s.damage,
            impulses: None,
            turn: None,
            limb: 0,
            kick: None,
            stun: 16,
            knockdown: false,
            counter_knockdown: false,
            rise: None,
            counter_stun: 20,
            guard_stun: 6,
            counter_damage: damage * 3 / 2,
            unblockable: false,
            volumes,
        }
    }
    pub fn motion(&self) -> String {
        match self.fighter.moves_of {
            m if m == self.fighter.group => format!("sc1_{}_{}", self.fighter.group, self.motion),
            m => format!("sc1_{}_as_{m}_{}", self.fighter.group, self.motion),
        }
    }
    pub fn connected(&mut self, _: &Contact) {
        self.connected = true;
    }
    pub fn hit(&mut self, h: &Contact, source: &View) {
        let d = (self.position() - source.position).with_y(0.).normalize_or_zero();
        self.shift(d * if h.blocked { 0.1 } else { 0.25 });
        if !h.blocked {
            self.health = (self.health - h.attack.damage).max(0);
            let stun = h.attack.stun.clamp(6, 75);
            self.play(self.fighter.moves.hit.unwrap_or(self.fighter.moves.stance), State::Hit(stun));
        }
    }
    pub fn release(&mut self, v: &View) {
        self.pose(v.position, v.forward, false);
    }
}
