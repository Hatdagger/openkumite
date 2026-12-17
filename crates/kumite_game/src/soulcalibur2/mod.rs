//! Local Soulcalibur II simulation driven by PS2 motions and command records.
mod commands;
mod grapple;
use commands::{Commands, Input, GUARD};
use data::Level;
mod arena;
pub mod data;
pub mod feet;
pub mod series;
use anyhow::Result;
use data::{Animation, Frame, Style};
use glam::{Mat4, Quat, Vec3};
pub use kumite_catalog::SC2_STAGES as STAGES;
use kumite_sim::input::Pad;
use std::path::Path;
pub const LIFE: i32 = 200;
pub const LIMIT: usize = 60 * 50;

/// Keep the same rigid transform for rendering and collision. Start on
/// the tiled area facing the altar, and along the length of the bridges.
pub fn stage_position(stage: usize, point: Vec3) -> Vec3 {
    let p = stage_direction(stage, point);
    if stage == 20 {
        p + Vec3::new(-0.9, 0., 1.25)
    } else {
        p
    }
}

/// Rotate an arena-space vector without applying the floor translation.
pub fn stage_direction(stage: usize, v: Vec3) -> Vec3 {
    match stage {
        20 => Vec3::new(-v.x, v.y, -v.z),
        370 | 398 => Vec3::new(v.z, v.y, -v.x),
        _ => v,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Idle,
    Advance,
    Retreat,
    Guard,
    Crouch,
    Strike(usize),
    Reach(usize),
    Throwing,
    Recover,
    Thrown,
    Repel,
    Parry,
    Repelled,
    Parried,
    Hurt,
}
pub struct Actor {
    pub slot: usize,
    pub style: Style,
    other_styles: std::collections::VecDeque<Style>,
    pub action: Action,
    pub frame: usize,
    pub life: i32,
    pub position: Vec3,
    pub elevation: f32,
    pub yaw: f32,
    /// Recent blade or kicking foot poses, in simulation ticks rather than rendered frames.
    pub swing: std::collections::VecDeque<[Vec3; 2]>,
    prev: Option<Frame>,
    paired: Option<Frame>,
    landed: bool,
    input: Input,
    follow: Option<(usize, usize)>,
    queue: Option<(usize, usize)>,
}
impl Actor {
    pub fn world(&self) -> Mat4 {
        Mat4::from_rotation_translation(Quat::from_rotation_y(self.yaw), self.position + Vec3::Y * (self.elevation + self.style.rest_lift))
    }

    fn new(root: &Path, slot: usize, seed: usize) -> Result<Self> {
        // Neither mimic owns a standard attack bank. Cycle matching weapons
        // and commands together. The original random selection is unresolved.
        let mut other_styles = std::collections::VecDeque::new();
        let style = if matches!(slot, 18 | 19) {
            for advance in [7, 13] {
                other_styles.push_back(Style::for_body(root, (seed + advance) % 18, slot)?);
            }
            Style::for_body(root, seed % 18, slot)?
        } else {
            Style::load(root, slot)?
        };
        Ok(Self {
            slot,
            style,
            other_styles,
            action: Action::Idle,
            frame: 0,
            life: LIFE,
            position: Vec3::ZERO,
            elevation: 0.,
            yaw: 0.,
            swing: Default::default(),
            prev: None,
            paired: None,
            landed: false,
            input: Input::default(),
            follow: None,
            queue: None,
        })
    }
    fn advance_style(&mut self) {
        if let Some(next) = self.other_styles.pop_front() {
            self.other_styles.push_back(std::mem::replace(&mut self.style, next));
        }
    }
    fn clip(&self) -> &Animation {
        match self.action {
            Action::Idle => &self.style.idle,
            Action::Advance => &self.style.forward,
            Action::Retreat => &self.style.back,
            Action::Guard => &self.style.guard,
            Action::Crouch => &self.style.crouch,
            Action::Strike(i) => &self.style.strikes[i].clip,
            Action::Hurt => &self.style.impact,
            Action::Reach(i) => &self.style.throws[i].reach,
            Action::Throwing | Action::Thrown | Action::Recover => &self.style.idle,
            Action::Repel => &self.style.defense[0],
            Action::Parry => &self.style.defense[1],
            Action::Repelled => &self.style.defense[2],
            Action::Parried => &self.style.defense[3],
        }
    }
    pub fn pose(&self) -> Frame {
        if let Some(frame) = &self.paired {
            return frame.clone();
        }
        let clip = self.clip();
        let f = clip.sample(self.frame.min(clip.ticks - 1));
        let blend = if self.action == Action::Recover { 14 } else { 5 };
        if let Some(prev) = &self.prev
            && self.frame < blend
        {
            prev.blend(&f, (self.frame + 1) as f32 / blend as f32)
        } else {
            f
        }
    }
    fn set(&mut self, action: Action) {
        if self.action == action {
            return;
        }
        self.prev = Some(self.pose());
        self.frame = 0;
        self.action = action;
        self.follow = None;
        if action == Action::Hurt {
            self.queue = None;
        }
        self.swing.clear();
        self.landed = false;
    }
    fn sample_swing(&mut self) {
        if let Action::Strike(i) = self.action {
            let hit = &self.style.strikes[i];
            if self.frame == 0 {
                self.swing.clear();
            }
            if let Some(segment) = self.frame.checked_sub(hit.start.saturating_sub(5)).and_then(|f| hit.arc.get(f)) {
                if self.swing.len() == 5 {
                    self.swing.pop_front();
                }
                let world = self.world();
                self.swing.push_back(segment.map(|p| world.transform_point3(p)));
                return;
            }
        }
        self.swing.clear();
    }
    fn active(&self) -> Option<usize> {
        if let Action::Strike(i) = self.action {
            let hit = &self.style.strikes[i];
            if !self.landed && (hit.start..=hit.end).contains(&self.frame) {
                return Some(i);
            }
        }
        None
    }
    fn step(&mut self, input: Pad, direction: Vec3) {
        let key = self.input.read(input, direction.x);
        let walking = (i32::from(input.right) - i32::from(input.left)) as f32 * direction.x.signum();
        let sidestep = (i32::from(input.down) - i32::from(input.up)) as f32;
        let guard = input.buttons & 8 != 0;
        if self.queue.is_some_and(|(_, age)| age > 7) {
            self.queue = None;
        }
        if let Some((_, age)) = &mut self.queue {
            *age += 1
        }
        self.frame += 1;
        if let Some(key) = key {
            if let Action::Strike(i) = self.action
                && self.follow.is_none()
                && let Some(link) = Commands::chain(&self.style.strikes, i, self.frame, key.buttons)
            {
                self.follow = Some(link);
                self.queue = None;
            } else if matches!(key.buttons, 9 | 10) && matches!(self.action, Action::Idle | Action::Advance | Action::Retreat | Action::Guard | Action::Crouch) {
                self.set(Action::Reach(usize::from(key.buttons == 10)));
                self.queue = None;
            } else if key.buttons == GUARD && matches!(key.direction, 4 | 6) && matches!(self.action, Action::Idle | Action::Advance | Action::Retreat | Action::Guard | Action::Crouch) {
                self.set(if key.direction == 6 { Action::Repel } else { Action::Parry });
                self.queue = None;
            } else if self.follow.is_none()
                && let Some(i) = self.style.commands.resolve(key)
            {
                self.queue = Some((i, 0));
            }
        }
        if let Some((i, at)) = self.follow
            && self.frame >= at
        {
            self.set(Action::Strike(i));
            self.follow = None;
            self.frame = 0;
            self.landed = false;
            self.swing.clear();
        }
        let locked = match self.action {
            Action::Strike(i) => self.frame < self.style.strikes[i].duration,
            Action::Hurt | Action::Reach(_) => self.frame < self.clip().ticks,
            Action::Repel | Action::Parry => self.frame < self.clip().ticks.clamp(14, 36),
            Action::Recover => self.frame < 14,
            Action::Repelled => self.frame < 16,
            Action::Parried => self.frame < 23,
            _ => false,
        };
        if !locked {
            self.yaw = direction.x.atan2(direction.z);
            let next = if guard {
                if input.down {
                    Action::Crouch
                } else {
                    Action::Guard
                }
            } else if let Some((attack, _)) = self.queue.take() {
                Action::Strike(attack)
            } else if walking > 0. {
                Action::Advance
            } else if walking < 0. {
                Action::Retreat
            } else {
                Action::Idle
            };
            if matches!(next, Action::Strike(_)) && next == self.action {
                self.frame = 0;
                self.landed = false;
            }
            self.set(next);
            if !matches!(next, Action::Strike(_)) && self.frame >= self.clip().ticks {
                self.frame = 0
            }
            if !guard && !matches!(next, Action::Strike(_)) {
                self.position += Vec3::new(-direction.z, 0., direction.x) * direction.x.signum() * sidestep * 0.035;
            }
        }
        let motion = self.clip().displacement(self.frame);
        let side = Vec3::new(direction.z, 0., -direction.x);
        if matches!(self.action, Action::Advance | Action::Retreat | Action::Strike(_) | Action::Reach(_)) {
            self.position += direction * motion.z.clamp(-0.3, 0.3) + side * motion.x.clamp(-0.3, 0.3);
        }
    }
}

// None means an attack passes overhead. An unsuccessful Guard Impact has
// recovery, not the protection of a held guard.
fn defense(action: Action, frame: usize, level: Level) -> Option<(bool, bool)> {
    let guard = match action {
        Action::Guard => level != Level::Low,
        Action::Crouch => match level {
            Level::High => return None,
            Level::Mid => false,
            _ => true,
        },
        Action::Repel if frame <= 8 && matches!(level, Level::High | Level::Mid) => return Some((true, true)),
        Action::Parry if frame <= 10 && matches!(level, Level::Mid | Level::Low) => return Some((true, true)),
        _ => false,
    };
    Some((guard, false))
}

// Test the moving segment against a vertical body volume. Sweep through
// intermediate orientations for fast cuts which cross in a single tick.
// The radius and height are provisional until hurt volumes are decoded.
fn swept_contact(swing: &std::collections::VecDeque<[Vec3; 2]>, center: Vec3, guard: bool) -> Option<Vec3> {
    let now = *swing.back()?;
    let prev = swing.iter().rev().nth(1).copied().unwrap_or(now);
    let radius = if guard { 0.43 } else { 0.32 };
    let count = ((prev[0].distance(now[0]).max(prev[1].distance(now[1])) / 0.12).ceil() as usize).clamp(1, 20);
    for step in (1..=count).rev() {
        let t = step as f32 / count as f32;
        let a = prev[0].lerp(now[0], t);
        let b = prev[1].lerp(now[1], t);
        let axis = b - a;
        let horizontal = axis * Vec3::new(1., 0., 1.);
        // Clip to the vertical span first. The closest horizontal point on
        // an overhead swing can be above the head while the edge intersects.
        let (min, max) = if axis.y.abs() > 1e-6 {
            let low = (center.y + 0.1 - a.y) / axis.y;
            let high = (center.y + 1.85 - a.y) / axis.y;
            (low.min(high).max(0.), low.max(high).min(1.))
        } else if (0.1..=1.85).contains(&(a.y - center.y)) {
            (0., 1.)
        } else {
            continue;
        };
        if min > max {
            continue;
        }
        let u = ((center - a).dot(horizontal) / horizontal.length_squared().max(1e-6)).clamp(min, max);
        let nearest = a + axis * u;
        let offset = nearest - center;
        if offset.x * offset.x + offset.z * offset.z <= radius * radius {
            return Some(nearest);
        }
    }
    None
}

/// Snapshot before knockback. Keep one event per defender so a trade
/// produces two contacts, even if a renderer skips the active tick.
pub struct Impact {
    pub contact: Option<Vec3>,
    pub pose: Frame,
    pub world: Mat4,
    pub toward_attacker: Vec3,
    pub level: data::Level,
    pub damage: i32,
    pub guarded: bool,
    pub deflected: bool,
    pub age: u8,
}
impl Impact {
    pub const TICKS: u8 = 30;
}

pub struct Fight {
    pub actors: [Actor; 2],
    pub time: usize,
    pub freeze: u8,
    pub impacts: [Option<Impact>; 2],
    pub result: Option<usize>,
    pub wins: [u8; 2],
    pub target_wins: u8,
    pub round: u8,
    pub training: bool,
    pub last_damage: i32,
    pub combo_damage: i32,
    pub finished: usize,
    arena: arena::Arena,
    pub ring_out: [bool; 2],
    shoe_contact: bool,
    seed: u32,
    pair: Option<grapple::Pair>,
}
impl Fight {
    pub fn match_over(&self) -> bool {
        self.wins.contains(&self.target_wins)
    }
    pub fn load(root: &Path, picks: [usize; 2]) -> Result<Self> {
        Self::on_stage(root, picks, STAGES[0])
    }
    pub fn on_stage(root: &Path, picks: [usize; 2], stage: usize) -> Result<Self> {
        anyhow::ensure!(STAGES.contains(&stage), "unknown arena record");
        let mut this = Self {
            actors: [Actor::new(root, picks[0], stage + picks[1] % 18)?, Actor::new(root, picks[1], stage + 3 + picks[0] % 18)?],
            time: 0,
            freeze: 0,
            impacts: [None, None],
            result: None,
            wins: [0; 2],
            target_wins: 2,
            round: 1,
            training: false,
            last_damage: 0,
            combo_damage: 0,
            finished: 0,
            arena: arena::Arena::load(root, stage)?,
            ring_out: [false; 2],
            shoe_contact: false,
            pair: None,
            seed: 0x534332,
        };
        this.reset();
        Ok(this)
    }
    pub fn floor_height(&self, point: Vec3) -> Option<f32> {
        self.arena.height(point)
    }
    pub fn reset(&mut self) {
        self.time = 0;
        self.last_damage = 0;
        self.combo_damage = 0;
        self.impacts = [None, None];
        self.result = None;
        self.freeze = 0;
        self.finished = 0;
        self.pair = None;
        self.ring_out = [false; 2];
        self.shoe_contact = false;
        let spacing = self.arena.start_x();
        for (i, p) in self.actors.iter_mut().enumerate() {
            p.position = Vec3::X * if i == 0 { -spacing } else { spacing };
            p.elevation = self.arena.height(p.position).unwrap_or(0.);
            p.yaw = if i == 0 { 1. } else { -1. } * std::f32::consts::FRAC_PI_2;
            p.life = LIFE;
            p.action = Action::Idle;
            p.frame = 0;
            p.paired = None;
            p.prev = None;
            p.swing.clear();
            p.input = Input::default();
            p.follow = None;
            p.queue = None;
            p.landed = false;
        }
    }
    /// Set up a close-range practice drill on the same floor as the start.
    pub fn practice_distance(&mut self, distance: f32) -> Result<()> {
        anyhow::ensure!(self.training && self.time == 0 && (0.65..=6.).contains(&distance), "expected a practice start distance from 0.65 to 6 metres");
        let x = Vec3::X * distance * 0.5;
        let positions = [-x, x];
        let heights = positions.map(|p| self.arena.height(p));
        let [Some(left), Some(right)] = heights else { anyhow::bail!("practice start outside arena") };
        for ((actor, position), elevation) in self.actors.iter_mut().zip(positions).zip([left, right]) {
            actor.position = position;
            actor.elevation = elevation;
        }
        Ok(())
    }
    pub fn cpu(&mut self, i: usize) -> Pad {
        if self.freeze > 0 || self.result.is_some() || self.pair.is_some() {
            return Pad::default();
        }
        let p = &self.actors[i];
        let other = &self.actors[1 - i];
        let v = other.position - p.position;
        let forward = v.x >= 0.;
        let distance = v.length();
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let coin = self.seed >> 16;
        let mut pad = Pad::default();
        // Use the same input windows as a player. Release between taps
        // and never issue an action by editing the opponent's state.
        if let Action::Strike(id) = p.action {
            let hit = &p.style.strikes[id];
            if p.follow.is_none() && distance < 2.4 && coin.is_multiple_of(3) {
                let mut options = hit.links.iter().filter(|l| l.from > 0 && (l.from..=l.until).contains(&(p.frame + 1)));
                let count = options.clone().count();
                if count > 0
                    && let Some(link) = options.nth((coin as usize / 3) % count)
                {
                    pad.buttons = link.button;
                }
            }
            return pad;
        }
        if matches!(p.action, Action::Reach(_) | Action::Hurt | Action::Repel | Action::Parry | Action::Repelled | Action::Parried) {
            return pad;
        }
        if let Action::Strike(id) = other.action {
            let incoming = &other.style.strikes[id];
            let response = (self.time.saturating_sub(other.frame) + i * 3) % 7;
            if distance < 2.3 && response < 4 && other.frame >= 4 && other.frame <= incoming.end {
                if response == 0 && other.frame + 5 >= incoming.start && other.frame + 2 <= incoming.start {
                    pad.right = if incoming.level == Level::Low { !forward } else { forward };
                    pad.left = !pad.right;
                } else if response == 0 && other.frame + 5 < incoming.start {
                    return pad;
                } else {
                    pad.down = incoming.level == Level::Low;
                }
                pad.buttons = GUARD;
                return pad;
            }
        }
        if matches!(other.action, Action::Reach(_)) && other.frame > 7 && (self.time.saturating_sub(other.frame) + i).is_multiple_of(3) {
            pad.down = true;
            pad.buttons = GUARD;
        } else if distance > 1.35 && !self.shoe_contact {
            pad.right = forward;
            pad.left = !forward;
            pad.up = v.x.abs() < 0.4;
        } else if coin.is_multiple_of(5) {
            let choice = coin / 5;
            if distance <= 1.55 && (choice.is_multiple_of(10) || (other.action == Action::Guard && choice.is_multiple_of(3))) {
                pad.buttons = if choice.is_multiple_of(2) { 9 } else { 10 };
            } else {
                pad.buttons = 1 << (choice % 3);
                match (choice / 3) % 13 {
                    0 | 1 => pad.down = true,
                    2 | 3 => {
                        pad.right = forward;
                        pad.left = !forward;
                    }
                    4 => {
                        pad.right = !forward;
                        pad.left = forward;
                    }
                    5 => pad.up = true,
                    6 => {
                        pad.down = true;
                        pad.right = forward;
                        pad.left = !forward;
                    }
                    7 => pad.buttons = [3, 5, 6][(choice % 3) as usize],
                    _ => {}
                }
            }
        }
        pad
    }

    pub fn step(&mut self, input: [Pad; 2]) {
        // Tick through hit stop and the post-KO hold. Pause skips step entirely.
        for slot in &mut self.impacts {
            if let Some(hit) = slot {
                hit.age += 1;
                if hit.age >= Impact::TICKS {
                    *slot = None;
                }
            }
        }
        if self.result.is_some() {
            self.finished += 1;
            if self.finished == 108 && !self.match_over() {
                self.round = self.round.saturating_add(1);
                for p in &mut self.actors {
                    p.advance_style();
                }
                self.reset()
            }
            return;
        }
        if self.freeze > 0 {
            self.freeze -= 1;
            return;
        }
        self.time += 1;
        if self.pair.is_some() {
            self.advance_pair(input);
        } else {
            self.exchange(input);
        }
        self.finish_tick();
    }
    fn exchange(&mut self, input: [Pad; 2]) {
        let previous = self.actors.each_ref().map(|a| a.position);
        let direction = (self.actors[1].position - self.actors[0].position).try_normalize().unwrap_or(Vec3::X);
        for (i, p) in self.actors.iter_mut().enumerate() {
            p.step(input[i], if i == 0 { direction } else { -direction });
        }
        let delta = self.actors[1].position - self.actors[0].position;
        let mut gap = (0.65 - delta.dot(direction)).max(0.);
        if delta.length_squared() < 1.65 * 1.65 && !self.actors.iter().any(|p| matches!(p.action, Action::Reach(_))) {
            let toes = self.actors.each_ref().map(feet::planted);
            gap = gap.max(feet::separation(&toes[0], &toes[1], direction));
        }
        self.shoe_contact = gap > 0.;
        if gap > 0. {
            let push = direction * gap * 0.5;
            self.actors[0].position -= push;
            self.actors[1].position += push;
        }
        for p in &mut self.actors {
            p.sample_swing();
        }
        let delta = self.actors[1].position - self.actors[0].position;
        let distance = delta.length();
        let mut contacts = [None, None];
        for (i, p) in self.actors.iter().enumerate() {
            if let Some(id) = p.active() {
                let hit = &p.style.strikes[id];
                let leg = hit.limb & 6 != 0;
                let reach = if leg {
                    1.48
                } else if p.style.owner == 23 {
                    1.30
                } else {
                    2.05
                };
                let forward = Vec3::new(p.yaw.sin(), 0., p.yaw.cos());
                let to = if i == 0 { delta } else { -delta };
                if forward.dot(to) <= distance * 0.50 {
                    continue;
                }
                let defender = &self.actors[1 - i];
                let Some((guard, deflected)) = defense(defender.action, defender.frame, hit.level) else { continue };
                let contact = if matches!(hit.limb, 2 | 4 | 0x10) && !p.swing.is_empty() {
                    let center = defender.position + Vec3::Y * defender.elevation;
                    let Some(point) = swept_contact(&p.swing, center, guard) else { continue };
                    Some(point)
                } else if distance <= reach {
                    None
                } else {
                    continue;
                };
                contacts[i] = Some(Impact {
                    contact,
                    pose: defender.pose(),
                    world: defender.world(),
                    toward_attacker: if i == 0 { -direction } else { direction },
                    level: hit.level,
                    damage: hit.damage,
                    guarded: guard,
                    deflected,
                    age: 0,
                });
            }
        }
        for (i, contact) in contacts.into_iter().enumerate() {
            let Some(hit) = contact else { continue };
            let (damage, guard) = (hit.damage, hit.guarded);
            self.actors[i].landed = true;
            if hit.deflected {
                let repel = self.actors[1 - i].action == Action::Repel;
                let attacker = &mut self.actors[i];
                attacker.set(Action::Hurt);
                attacker.position += hit.toward_attacker * if repel { 0.41 } else { 0.16 };
                self.actors[1 - i].set(if repel { Action::Repelled } else { Action::Parried });
                self.freeze = 6;
                self.impacts[1 - i] = Some(hit);
                continue;
            }
            let defender = &mut self.actors[1 - i];
            defender.position += direction * (if i == 0 { 1. } else { -1. }) * if guard { 0.08 } else { 0.23 };
            if !guard {
                if self.training && i == 0 {
                    self.last_damage = damage;
                    self.combo_damage = if defender.action == Action::Hurt { self.combo_damage.saturating_add(damage) } else { damage };
                }
                defender.life = (defender.life - damage).max(0);
                defender.queue = None;
                defender.set(Action::Hurt);
                defender.frame = 0;
            }
            self.freeze = self.freeze.max(if guard { 3 } else { 5 });
            self.impacts[1 - i] = Some(hit);
        }
        for (i, p) in self.actors.iter_mut().enumerate() {
            match self.arena.constrain(previous[i], &mut p.position) {
                Some(height) => p.elevation = height,
                None if self.training => {
                    p.position = previous[i];
                    p.life = LIFE;
                }
                None => {
                    self.ring_out[i] = true;
                    p.life = 0;
                }
            }
            if self.training && (p.life <= 0 || (self.time.is_multiple_of(240) && p.action == Action::Idle)) {
                p.life = LIFE;
            }
        }
        self.try_grab(input);
    }
    fn finish_tick(&mut self) {
        if self.training && self.pair.is_none() {
            for actor in &mut self.actors {
                if actor.life == 0 {
                    actor.life = LIFE;
                }
            }
        }
        if !self.training && (self.time >= LIMIT || self.actors.iter().any(|p| p.life == 0)) {
            let winner = match self.actors[0].life.cmp(&self.actors[1].life) {
                std::cmp::Ordering::Greater => 0,
                std::cmp::Ordering::Less => 1,
                _ => 2,
            };
            if winner < 2 {
                self.wins[winner] += 1
            }
            self.result = Some(winner);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blade_must_cross_the_target_and_respect_elevation() {
        let slice = |x| [Vec3::new(x, 1., -1.), Vec3::new(x, 1., 0.2)];
        let mut swing = std::collections::VecDeque::from([slice(-0.8)]);
        assert_eq!(swept_contact(&swing, Vec3::ZERO, false), None);
        swing.push_back(slice(0.8));
        assert!(swept_contact(&swing, Vec3::ZERO, false).is_some());
        assert!(swept_contact(&swing, Vec3::Y * 2., false).is_none());
        assert!(swept_contact(&swing, Vec3::Z, false).is_none());
        let guard = std::collections::VecDeque::from([slice(0.39)]);
        assert!(swept_contact(&guard, Vec3::ZERO, false).is_none());
        assert!(swept_contact(&guard, Vec3::ZERO, true).is_some());
        let downward = std::collections::VecDeque::from([[Vec3::Y * 2.2, Vec3::Y]]);
        assert!(swept_contact(&downward, Vec3::ZERO, false).is_some());
    }
    #[test]
    fn shrine_turn_preserves_height_and_other_arenas() {
        let point = Vec3::new(2., 0.5, -1.);
        assert_eq!(stage_position(20, point), Vec3::new(-2.9, 0.5, 2.25));
        assert_eq!(stage_direction(20, point), Vec3::new(-2., 0.5, 1.));
        assert_eq!(stage_position(48, point), point);
    }
    #[test]
    #[ignore = "needs an exported US disc in OK_SC2"]
    fn practice_counts_unguarded_hits_and_clears_on_reset() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").expect("set OK_SC2"));
        let mut fight = Fight::on_stage(&root, [0, 2], 20)?;
        fight.training = true;
        for guard in [true, false] {
            fight.reset();
            fight.practice_distance(1.)?;
            let mut seen = 0;
            for tick in 0..120 {
                let mut input = [Pad::default(), Pad::default()];
                input[0].buttons = if tick == 0 { 1 } else { 0 };
                if guard {
                    input[1].buttons = 8;
                }
                fight.step(input);
                if let Some(hit) = &fight.impacts[1] {
                    assert_eq!(hit.guarded, guard);
                    assert_eq!(hit.age, seen);
                    assert_eq!(hit.level, data::Level::High);
                    assert!(hit.toward_attacker.x < -0.99);
                    seen += 1;
                }
            }
            assert_eq!(seen, Impact::TICKS);
            assert!(fight.impacts.iter().all(Option::is_none));
            assert!(fight.actors[0].swing.is_empty());
            let expected = if guard { 0 } else { fight.actors[0].style.strikes[0].damage };
            assert_eq!(fight.last_damage, expected);
            assert_eq!(fight.combo_damage, expected);
            assert_eq!(fight.actors[1].life, LIFE - expected);
        }
        fight.reset();
        assert_eq!((fight.last_damage, fight.combo_damage), (0, 0));
        Ok(())
    }
    #[test]
    #[ignore = "needs an exported US disc in OK_SC2"]
    fn double_knockout_keeps_both_contacts_once_and_then_fades() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").expect("set OK_SC2"));
        let mut fight = Fight::on_stage(&root, [0, 0], 20)?;
        assert!(fight.practice_distance(1.).is_err());
        for (actor, x) in fight.actors.iter_mut().zip([-0.55, 0.55]) {
            actor.position = Vec3::X * x;
            actor.life = 1;
            actor.action = Action::Strike(0);
        }
        for _ in 0..40 {
            fight.step(Default::default());
            if fight.result.is_some() {
                break;
            }
        }
        assert_eq!(fight.result, Some(2));
        for age in 0..Impact::TICKS {
            for hit in &fight.impacts {
                let hit = hit.as_ref().expect("both strikes connect");
                assert_eq!(hit.age, age);
                assert!(!hit.guarded);
            }
            fight.step(Default::default());
        }
        assert!(fight.impacts.iter().all(Option::is_none));
        fight.reset();
        assert!(fight.actors.iter().all(|p| p.swing.is_empty()));
        Ok(())
    }
    #[test]
    #[ignore = "needs an exported US disc in OK_SC2"]
    fn shrine_training_hits_match_us_disc() -> Result<()> {
        use data::Level::{High, Mid};
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").expect("set OK_SC2"));
        let mut fight = Fight::on_stage(&root, [0, 2], 20)?;
        fight.training = true;
        assert!(fight.practice_distance(f32::NAN).is_err());
        assert!(fight.practice_distance(0.).is_err());
        for (i, (damage, level)) in [(13, High), (17, Mid), (14, High)].into_iter().enumerate() {
            fight.reset();
            fight.practice_distance(1.25)?;
            fight.actors[0].action = Action::Strike(i);
            for _ in 0..30 {
                fight.step(Default::default());
                if fight.impacts[1].is_some() {
                    break;
                }
            }
            let hit = fight.impacts[1].as_ref().expect("missing contact");
            assert_eq!((hit.damage, hit.level), (damage, level));
            assert_eq!(fight.last_damage, damage);
            assert!(fight.actors[0].swing.len() > 1);
            assert!(hit.contact.is_some());
            assert!(fight.actors[0].frame >= fight.actors[0].style.strikes[i].start);
            let point = hit.world.w_axis;
            assert_ne!(point, fight.actors[1].world().w_axis);
            for _ in 0..8 {
                fight.step(Default::default());
                assert_eq!(fight.impacts[1].as_ref().unwrap().world.w_axis, point);
            }
        }
        Ok(())
    }
    #[test]
    #[ignore = "needs an exported US disc in OK_SC2"]
    fn all_styles_step() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").expect("set OK_SC2"));
        let names = data::roster(&root)?;
        assert_eq!(names.len(), 24);
        for (i, name) in names.iter().enumerate() {
            let mut fight = Fight::load(&root, [i, (i + 1) % 24])?;
            for _ in 0..1800 {
                let input = [fight.cpu(0), fight.cpu(1)];
                fight.step(input);
                for actor in &fight.actors {
                    let frame = actor.pose();
                    assert!(actor.position.is_finite() && frame.pose.root.is_finite());
                    if actor.action == Action::Idle {
                        assert!((0.3..1.8).contains(&frame.pose.root.y), "invalid idle height for {name}");
                    }
                    assert!(frame.pose.joints.iter().flatten().all(|q| q.is_normalized()));
                }
            }
            eprintln!("{name} {:?} {:?}", fight.wins, fight.actors.each_ref().map(|p| p.life));
            assert!(fight.wins != [0, 0] || fight.actors.iter().any(|p| p.life < LIFE), "{name}");
        }
        Ok(())
    }
}
