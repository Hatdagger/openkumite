//! Local Soulcalibur II simulation driven by PS2 motions and command records.
mod checksum;
mod collision;
mod commands;
mod cpu;
mod finish;
mod grapple;
mod ground;
pub mod hands;
pub mod master;
mod maxi;
mod movement;
pub mod practice;
mod reaction;
mod routes;
use commands::{Input, GUARD};
use data::Level;
pub mod arena;
pub mod data;
pub mod feet;
pub mod guest;
pub mod series;
use anyhow::Result;
use data::{Animation, Frame, Style};
use glam::{Mat4, Quat, Vec3};
pub use kumite_catalog::SC2_STAGES as STAGES;
use kumite_sim::input::Pad;
use std::{path::Path, sync::Arc};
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

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Action {
    Idle,
    Advance,
    Retreat,
    Step(u8),
    Guard,
    Crouch,
    Strike(usize),
    Jump(usize),
    Reach(usize),
    Throwing,
    Recover,
    Thrown,
    Repel,
    Parry,
    Repelled,
    Parried,
    Hurt,
    Down,
    GetUp,
}
#[derive(Clone, Copy, Hash)]
struct BufferedAttack {
    attack: usize,
    key: commands::Key,
    age: u8,
}
#[derive(Clone)]
pub struct Actor {
    pub fall_distance: f32,
    pub slot: usize,
    pub style: Arc<Style>,
    other_styles: std::collections::VecDeque<Arc<Style>>,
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
    response: reaction::ResponseState,
    travel: movement::Travel,
    input: Input,
    follow: Option<routes::Link>,
    stance_follow: Option<routes::Link>,
    queue: Option<BufferedAttack>,
}
impl Actor {
    pub fn world(&self) -> Mat4 {
        Mat4::from_rotation_translation(Quat::from_rotation_y(self.yaw), self.position + Vec3::Y * (self.elevation + self.style.rest_lift - self.fall_distance))
    }

    fn new(root: &Path, slot: usize, seed: usize, weapon: usize) -> Result<Self> {
        // Neither mimic owns a standard attack bank. Cycle matching weapons
        // and commands together. The original random selection is unresolved.
        let mut other_styles = std::collections::VecDeque::new();
        let style = if matches!(slot, 18 | 19) {
            for advance in [7, 13] {
                other_styles.push_back(Arc::new(Style::for_body(root, (seed + advance) % 18, slot)?));
            }
            Style::for_body(root, seed % 18, slot)?
        } else {
            Style::equipped(root, slot, slot, weapon)?
        };
        Ok(Self {
            slot,
            style: Arc::new(style),
            fall_distance: 0.,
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
            response: Default::default(),
            travel: Default::default(),
            input: Input::default(),
            follow: None,
            stance_follow: None,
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
            Action::Step(row) => self.style.movement.clip(row),
            Action::Guard => &self.style.guard,
            Action::Crouch => &self.style.crouch,
            Action::Strike(i) => &self.style.strikes[i].clip,
            Action::Hurt | Action::Down | Action::GetUp => self.response.row.and_then(|id| self.style.reactions.clip(id)).unwrap_or(&self.style.impact),
            Action::Jump(i) => &self.style.jump[i],
            Action::Reach(i) => &self.style.throws[i].reach,
            Action::Throwing | Action::Thrown | Action::Recover => &self.style.idle,
            Action::Repel => &self.style.defense[0],
            Action::Parry => &self.style.defense[1],
            Action::Repelled => &self.style.defense[2],
            Action::Parried => &self.style.defense[3],
        }
    }
    pub fn pose(&self) -> Frame {
        self.pose_at(self.frame)
    }
    fn pose_at(&self, tick: usize) -> Frame {
        if let Some(frame) = &self.paired {
            return frame.clone();
        }
        let clip = self.clip();
        let mut f =
            if self.action.travel().is_some() { clip.sample_at(self.travel.sample()) } else { clip.sample(if self.action == Action::Down { clip.ticks - 1 } else { tick.min(clip.ticks - 1) }) };
        // The program turns the body and weapon without steering root
        // travel. A continuation can reuse this clip but has its own program.
        if let Action::Strike(i) = self.action
            && let Some(turn) = &self.style.strikes[i].turn
        {
            f.pose.yaw += turn.yaw(self.clip().clock.position(tick) / 100);
        }
        if self.response.height > 0. {
            f.pose.root.y = self.response.height;
        }
        let blend = if self.action == Action::Recover { 14 } else { 5 };
        if let Some(prev) = &self.prev
            && tick < blend
        {
            prev.blend(&f, (tick + 1) as f32 / blend as f32)
        } else {
            f
        }
    }
    fn set(&mut self, action: Action) {
        if self.action == action {
            return;
        }
        self.prev = Some(self.pose());
        self.response = Default::default();
        self.frame = 0;
        self.action = action;
        self.travel = Default::default();
        self.follow = None;
        self.stance_follow = None;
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
            if (hit.start.saturating_sub(5)..hit.end + 3).contains(&self.frame)
                && let Some(segment) = collision::trail(self, hit.mask)
            {
                if self.swing.len() == 5 {
                    self.swing.pop_front();
                }
                self.swing.push_back(segment);
                return;
            }
        }
        self.swing.clear();
    }
    fn active(&self) -> Option<usize> {
        if let Action::Strike(i) = self.action {
            let hit = &self.style.strikes[i];
            if hit.damage > 0 && !self.landed && (hit.start..=hit.end).contains(&self.frame) {
                return Some(i);
            }
        }
        None
    }
    #[cfg(test)]
    fn step(&mut self, input: Pad, direction: Vec3, distance: u16) {
        self.step_relative(input, direction, distance, direction.x, false);
    }
    fn face(&mut self, direction: Vec3) {
        let yaw = direction.x.atan2(direction.z);
        if let Some(last) = &mut self.prev {
            last.pose.yaw += self.yaw - yaw;
        }
        self.yaw = yaw;
    }
    fn step_relative(&mut self, input: Pad, direction: Vec3, distance: u16, screen: f32, target_down: bool) {
        let key = self.input.read(input, screen).or_else(|| {
            let k = self.input.motion_entry()?;
            self.style.commands.resolve(k).map(|_| k)
        });
        let walking = (i32::from(input.right) - i32::from(input.left)) as f32 * screen.signum();
        let sidestep = (i32::from(input.down) - i32::from(input.up)) as f32;
        let guard = input.buttons & 8 != 0;
        if self.queue.is_some_and(|q| q.age > 7) {
            self.queue = None;
        }
        if let Some(q) = &mut self.queue {
            q.age += 1
        }
        self.frame += 1;
        if key.is_some_and(|k| self.ground_attack(k)) {
            return;
        }
        if self.step_response(input) {
            return;
        }
        if target_down
            && self.frame == 1
            && let Action::Strike(i) = self.action
            && let Some(entry) = self.style.floor_entries.iter().find(|m| m.from == Some(self.style.strikes[i].row))
        {
            self.set(Action::Strike(entry.attack));
            self.frame = 1;
        }
        if let Action::Strike(i) = self.action {
            if self.style.owner == maxi::STYLE {
                self.buffer_loop_input(i, key, distance);
            }
            let hit = &self.style.strikes[i];
            if self.follow.is_none() {
                self.follow = hit.links.iter().find(|l| l.contact.is_none_or(|needed| needed == self.landed) && l.matches(self.frame, key, &self.input, distance)).copied();
                if self.follow.is_some() {
                    self.queue = None;
                }
            }
            if hit.damage == 0 && key.is_some_and(|k| k.buttons == GUARD) && self.follow.is_none() && (hit.next.is_some() || !hit.links.is_empty()) {
                self.set(Action::Guard);
                self.queue = None;
            }
        }
        if let Action::Reach(i) = self.action
            && let Some(link) = self.style.throws[i].release
            && link.matches(self.frame, key, &self.input, distance)
        {
            let at = self.frame;
            self.set(Action::Reach(link.row));
            self.frame = at.min(self.clip().ticks - 1);
        }
        if let Action::Jump(i) = self.action {
            if self.frame <= 23
                && let Some(k) = key
                && (k.buttons & 7).count_ones() == 1
            {
                let key = commands::Key { direction: [8, 9, 7][i], buttons: k.buttons & 7, motion: if self.frame >= 8 { commands::Motion::LateJump } else { commands::Motion::Standing } };
                if let Some(id) = self.style.commands.resolve(key) {
                    let tick = self.frame;
                    self.set(Action::Strike(id));
                    self.frame = tick.min(self.style.strikes[id].duration - 1);
                }
            }
        } else if let Some(key) = key {
            let free = self.action.free();
            // A style-specific guard motion can take precedence over a
            // parry. Voldo's turning B+G also has a separate entry clip
            // that must finish before the reach starts.
            let special = if free && key.buttons & GUARD != 0 {
                self.style.commands.0.iter().find_map(|&(k, id)| {
                    if k != key {
                        return None;
                    }
                    let rear = matches!(self.style.strikes[id].next, Some(Action::Reach(_))) && (Quat::from_rotation_y(-self.yaw) * direction).z < 0.;
                    // A directional command grab can begin with a
                    // damaging strike. Check it before the generic reach.
                    (rear || k.direction != 5 && matches!(k.buttons, 9 | 10) || matches!(k.motion, commands::Motion::QuarterBack | commands::Motion::QuarterForward)).then_some(id)
                })
            } else {
                None
            };
            if let Some(id) = special {
                self.set(Action::Strike(id));
                self.queue = None;
            } else if key.buttons == GUARD && key.direction >= 7 && free {
                self.set(Action::Jump(match key.direction {
                    9 => 1,
                    7 => 2,
                    _ => 0,
                }));
                self.queue = None;
            } else if let Some(kind) = grapple::Throw::resolve(&self.style.throws, key)
                && free
            {
                self.set(Action::Reach(kind));
                self.queue = None;
            } else if key.buttons == GUARD && matches!(key.direction, 4 | 6) && free {
                self.set(if key.direction == 6 { Action::Repel } else { Action::Parry });
                self.queue = None;
            } else if self.follow.is_none()
                && let Some(i) = self.style.commands.resolve(key)
            {
                self.queue = Some(BufferedAttack { attack: i, key, age: 0 });
            }
        }
        if let Some(link) = self.follow
            && self.frame >= link.switch
        {
            // Carry the motion frame across a release, not the time spent
            // holding the slower version of the move.
            let at = if link.carry { self.clip().clock.position(self.frame) / 100 } else { link.enter };
            if link.grab {
                self.set(Action::Reach(link.row));
                self.frame = at.min(self.clip().ticks - 1);
            } else {
                let track = self.landed && !link.carry && matches!(self.action, Action::Strike(i) if self.style.strikes[i].motion != self.style.strikes[link.row].motion);
                let pending = self.stance_follow.take();
                let dest = self.release_on_entry(link.row, distance);
                self.set(Action::Strike(dest));
                self.follow = pending;
                if track {
                    self.face(direction);
                }
                self.frame = self.clip().clock.elapsed(at).min(self.style.strikes[dest].duration - 1);
            }
        } else if let Action::Strike(i) = self.action
            && self.frame >= self.style.strikes[i].duration
            && let Some(next) = self.style.strikes[i].next
        {
            if next == Action::Down {
                self.start_prone(1);
                return;
            }
            self.set(next);
            if matches!(next, Action::Reach(_)) {
                self.face(direction);
            }
            self.frame = 0;
        }
        let locked = match self.action {
            Action::Strike(i) => {
                let hit = &self.style.strikes[i];
                let can_interrupt = self.landed && self.queue.is_some() && self.follow.is_none() && hit.next.is_none();
                self.frame < if can_interrupt { hit.recover_at } else { hit.duration }
            }
            Action::Hurt | Action::Jump(_) | Action::Reach(_) => self.frame < self.clip().ticks,
            Action::Repel | Action::Parry => self.frame < self.clip().ticks.clamp(14, 36),
            Action::Recover => self.frame < 14,
            Action::Repelled => self.frame < 16,
            Action::Parried => self.frame < 23,
            _ => false,
        };
        if !locked {
            let facing = Quat::from_rotation_y(-self.yaw) * direction;
            // A strike buffered during a pass must turn through its motion.
            // Snapping the heading first would play an ordinary front attack.
            if facing.z < 0.
                && let Some(q) = &mut self.queue
                && matches!(q.key.buttons, 1 | 2 | 4)
            {
                let index = usize::from(facing.x < 0.) * 6 + q.key.buttons.trailing_zeros() as usize * 2 + usize::from(q.key.direction > 3);
                q.attack = self.style.turned[index];
            } else if self.action == Action::Idle && self.queue.is_none() && !guard && walking == 0. && sidestep == 0. {
                // An idle target cannot spin instantly through a sidestep.
                // Nightmare's low stance launcher can reach the flank.
                let turn = 1.5_f32.to_radians();
                self.yaw += facing.x.atan2(facing.z).clamp(-turn, turn);
            } else {
                self.yaw = direction.x.atan2(direction.z);
            }
            let next = if guard && (self.queue.is_none() || key.is_none_or(|k| k.buttons & 7 == 0)) {
                if input.down {
                    Action::Crouch
                } else {
                    Action::Guard
                }
            } else if let Some(q) = self.queue.take() {
                let floor = self.style.floor_entries.iter().find(|m| target_down && m.from.is_none() && q.key.direction == 2 && q.key.buttons == m.buttons);
                Action::Strike(floor.map_or(q.attack, |m| m.attack))
            } else {
                self.locomotion(direction, screen, distance);
                return;
            };
            if matches!(next, Action::Strike(_)) && next == self.action {
                self.frame = 0;
                self.landed = false;
            }
            self.set(next);
            // A direction pressed with the opening chord is already
            // released on the next tick in a one-frame Practice input.
            if let Action::Strike(i) = next {
                self.follow = self.style.strikes[i].links.iter().find(|l| l.matches_opening(&self.input, distance)).copied();
            }
            if !matches!(next, Action::Strike(_)) && self.frame >= self.clip().ticks {
                self.frame = 0
            }
        }
        if let Action::Strike(id) = self.action
            && let Some(orbit) = &self.style.strikes[id].orbit
            && orbit.contains(&(self.clip().clock.position(self.frame) / 100))
        {
            self.yaw = direction.x.atan2(direction.z);
        }
        let motion = self.clip().displacement(self.frame);
        // A committed strike follows the heading used by its pose. Steering
        // root motion at the target every tick erases off-axis passes such
        // as Xianghua's forward+B+K and leaves the blade on the wrong side.
        let direction = if matches!(self.action, Action::Strike(_)) { Vec3::new(self.yaw.sin(), 0., self.yaw.cos()) } else { direction };
        let side = Vec3::new(direction.z, 0., -direction.x);
        if matches!(self.action, Action::Strike(_) | Action::Jump(_) | Action::Reach(_)) {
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

/// Snapshot before knockback. Keep one event per defender so a trade
/// produces two contacts, even if a renderer skips the active tick.
#[derive(Clone)]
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

/// Clones are rollback checkpoints. Motion banks and collision meshes are shared.
#[derive(Clone)]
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
    pub mission: Option<master::Challenge>,
    pub last_damage: i32,
    pub last_percent: u8,
    pub combo_damage: i32,
    pub finished: usize,
    arena: Arc<arena::Arena>,
    pub ring_out: [bool; 2],
    right: Vec3,
    shoe_contact: bool,
    opponents: cpu::Opponents,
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
        Self::equipped(root, picks, stage, [0, 0])
    }
    pub fn equipped(root: &Path, picks: [usize; 2], stage: usize, weapons: [usize; 2]) -> Result<Self> {
        anyhow::ensure!(STAGES.contains(&stage), "unknown arena record");
        let actors = [Actor::new(root, picks[0], stage + picks[1] % 18, weapons[0])?, Actor::new(root, picks[1], stage + 3 + picks[0] % 18, weapons[1])?];
        let mut this = Self::from_actors(actors, arena::Arena::load(root, stage)?);
        this.reset();
        Ok(this)
    }
    fn from_actors(actors: [Actor; 2], arena: arena::Arena) -> Self {
        Self {
            actors,
            time: 0,
            freeze: 0,
            impacts: [None, None],
            result: None,
            wins: [0; 2],
            target_wins: 2,
            round: 1,
            training: false,
            mission: None,
            last_damage: 0,
            last_percent: 100,
            combo_damage: 0,
            finished: 0,
            arena: Arc::new(arena),
            ring_out: [false; 2],
            right: Vec3::X,
            shoe_contact: false,
            pair: None,
            opponents: Default::default(),
        }
    }
    pub fn floor_height(&self, point: Vec3) -> Option<f32> {
        self.arena.height(point)
    }
    /// A cutscene uses the same wall segments as combat, but stepping
    /// off the platform during root motion must not trigger a ring-out.
    pub fn presentation_ground(&self, actor: &Actor, shift: Vec3) -> Vec3 {
        let start = actor.position;
        let mut end = start + shift;
        self.arena.block_walls(start, &mut end);
        if let Some(y) = self.arena.height(end) {
            return end + Vec3::Y * y;
        }
        let mut valid = start;
        let mut y = actor.elevation;
        for _ in 0..10 {
            let mid = valid.lerp(end, 0.5);
            if let Some(h) = self.arena.height(mid) {
                valid = mid;
                y = h
            } else {
                end = mid
            }
        }
        valid + Vec3::Y * y
    }
    pub fn reset(&mut self) {
        self.reset_cpu();
        self.time = 0;
        self.last_damage = 0;
        self.last_percent = 100;
        self.combo_damage = 0;
        self.impacts = [None, None];
        self.result = None;
        self.freeze = 0;
        self.finished = 0;
        self.pair = None;
        self.ring_out = [false; 2];
        self.shoe_contact = false;
        self.right = Vec3::X;
        let spacing = self.arena.start_x();
        for (i, p) in self.actors.iter_mut().enumerate() {
            p.position = Vec3::X * if i == 0 { -spacing } else { spacing };
            p.elevation = self.arena.height(p.position).unwrap_or(0.);
            p.yaw = if i == 0 { 1. } else { -1. } * std::f32::consts::FRAC_PI_2;
            p.life = LIFE;
            p.fall_distance = 0.;
            p.action = Action::Idle;
            p.frame = 0;
            p.paired = None;
            p.response = Default::default();
            p.prev = None;
            p.swing.clear();
            p.input = Input::default();
            p.travel = Default::default();
            p.follow = None;
            p.stance_follow = None;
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
    pub fn time_limit(&self) -> usize {
        self.mission.as_ref().map_or(LIMIT, |rule| rule.limit)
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
            self.finished = self.finished.saturating_add(1);
            self.finish_motion();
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
            if self.pair.is_none() {
                let facing = self.facing_sign();
                for (i, actor) in self.actors.iter_mut().enumerate() {
                    actor.input.during_stop(input[i], if i == 0 { facing } else { -facing });
                }
            }
            self.freeze -= 1;
            return;
        }
        self.right = self.screen_right();
        self.time += 1;
        let mut mission = self.mission.take();
        let mut input = input;
        if let Some(rule) = &mut mission {
            rule.before(self, &mut input);
        }
        if self.pair.is_some() {
            self.advance_pair(input);
        } else {
            self.exchange(input);
        }
        if let Some(rule) = &mut mission {
            rule.after(self);
        }
        self.mission = mission;
        self.finish_tick();
    }
    fn exchange(&mut self, input: [Pad; 2]) {
        let previous = self.actors.each_ref().map(|a| a.position);
        let active_next = self.actors.each_ref().map(|a| {
            if let Action::Reach(id) = a.action {
                return a.style.throws[id].active.contains(&(a.frame + 1));
            }
            let Action::Strike(id) = a.action else { return false };
            let hit = &a.style.strikes[id];
            hit.damage > 0 && !a.landed && (hit.start..=hit.end).contains(&(a.frame + 1))
        });
        let last: [_; 2] = std::array::from_fn(|i| if active_next.contains(&true) { collision::Pose::sample(&self.actors[i], active_next[i]) } else { None });
        let distance = (previous[0].distance(previous[1]) * 1000.) as u16;
        let direction = (self.actors[1].position - self.actors[0].position).try_normalize().unwrap_or(Vec3::X);
        let prone = self.actors.each_ref().map(Actor::downed);
        let screen = self.facing_sign();
        for (i, p) in self.actors.iter_mut().enumerate() {
            let axis = if i == 0 { direction } else { -direction };
            p.step_relative(input[i], axis, distance, if i == 0 { screen } else { -screen }, prone[1 - i]);
            // Resolve motion before sampling weapon, hurt and throw positions.
            let goal = p.position;
            self.arena.block_walls(previous[i], &mut p.position);
            p.wall_contact(p.position - goal);
        }
        let delta = self.actors[1].position - self.actors[0].position;
        let direction = delta.try_normalize().unwrap_or(direction);
        // During a frontal string the attacker keeps driving forward.
        // Pushing along the new line of centres each tick turns a small
        // lateral step into an orbit around the hit opponent.
        let push = self
            .actors
            .iter()
            .enumerate()
            .find_map(|(i, actor)| {
                if !matches!(actor.action, Action::Strike(_)) || self.actors[1 - i].action != Action::Hurt {
                    return None;
                }
                let axis = Vec3::new(actor.yaw.sin(), 0., actor.yaw.cos()) * if i == 0 { 1. } else { -1. };
                (axis.dot(direction) > 0.75).then_some(axis)
            })
            .unwrap_or(direction);
        let separate = self.actors.iter().all(|p| !p.airborne() && !p.downed());
        let mut gap = if separate { (0.65 - delta.length()).max(0.) } else { 0. };
        // A foot passing low through an attack is not a planted shoe.
        // It must not move both roots before the weapon is sampled.
        if separate && delta.length_squared() < 1.65 * 1.65 && !self.actors.iter().any(|p| matches!(p.action, Action::Reach(_) | Action::Strike(_))) {
            // A forward run starts moving the stationary partner before
            // the hard body limit. Split the closing motion, allowing the
            // same wall solver to transfer any blocked part to the runner.
            if distance <= 1400 && self.actors.iter().any(|a| matches!(a.action, Action::Step(61..=63))) {
                let closing = (previous[0].distance(previous[1]) - delta.length()).max(0.);
                let pressure = (1.7 - delta.length()).clamp(0., 1.) * 0.4;
                gap = gap.max(closing * pressure);
            }
            let toes = self.actors.each_ref().map(feet::planted);
            gap = gap.max(feet::separation(&toes[0], &toes[1], direction));
        }
        self.shoe_contact = gap > 0.;
        if gap > 0. {
            let direction = push;
            gap /= push.dot(delta.normalize_or_zero()).max(0.75);
            let starts = self.actors.each_ref().map(|p| p.position);
            let mut moved = [0.; 2];
            for (i, actor) in self.actors.iter_mut().enumerate() {
                let away = if i == 0 { -direction } else { direction };
                actor.position += away * gap * 0.5;
                self.arena.block_walls(starts[i], &mut actor.position);
                moved[i] = (actor.position - starts[i]).dot(away);
            }
            // A pinned fighter cannot accept half the separation. Give the
            // unblocked partner the remainder before resolving contact.
            let remaining = gap - moved[0] - moved[1];
            if remaining > 0.00001 {
                let i = usize::from(moved[1] > moved[0]);
                let p = &mut self.actors[i].position;
                *p += if i == 0 { -direction } else { direction } * remaining;
                self.arena.block_walls(starts[i], p);
            }
        }
        for p in &mut self.actors {
            p.sample_swing();
        }
        let mut contacts = [None, None];
        for (i, p) in self.actors.iter().enumerate() {
            if let Some(id) = p.active() {
                let hit = &p.style.strikes[id];
                let defender = &self.actors[1 - i];
                if !hit.blow.accepts(defender) {
                    continue;
                }
                let Some((guard, deflected)) = defense(defender.action, defender.frame, hit.level) else { continue };
                // At the first active frame a falling target may already
                // have passed the weapon. The preceding windup cannot hit.
                // Continue to sweep between consecutive active samples.
                let first_air_sample = p.frame == hit.start && defender.airborne();
                let prev = if active_next[i] && p.frame > 0 && !first_air_sample { [last[i].as_ref(), last[1 - i].as_ref()] } else { [None, None] };
                let Some(point) = collision::contact(p, defender, hit.mask, prev) else { continue };
                contacts[i] = Some((
                    hit.blow,
                    defender.counterable(),
                    Impact {
                        contact: Some(point),
                        pose: defender.pose(),
                        world: defender.world(),
                        toward_attacker: if i == 0 { -direction } else { direction },
                        level: hit.level,
                        damage: hit.damage,
                        guarded: guard,
                        deflected,
                        age: 0,
                    },
                ));
            }
        }
        let mut capture = None;
        let trade = contacts.iter().all(Option::is_some);
        for (i, contact) in contacts.into_iter().enumerate() {
            let Some((blow, counter, mut hit)) = contact else { continue };
            let attacker = &self.actors[i];
            let defender = &self.actors[1 - i];
            let heading = Vec3::new(attacker.yaw.sin(), 0., attacker.yaw.cos());
            // A circling strike changes sides after it commits to a heading.
            // Its impact comes from the final line between the two fighters.
            let orbit = matches!(attacker.action, Action::Strike(id) if attacker.style.strikes[id].orbit.is_some());
            let alignment = heading.dot(-hit.toward_attacker);
            let frontal = reaction::direction(defender.yaw, heading) == 0;
            let away = if !orbit && (alignment > 0.75 || (frontal && alignment > 0.5)) { heading } else { -hit.toward_attacker };
            let reaction::Damage { applied: damage, single, percent, remainder } = defender.damage_scale(hit.damage, away, hit.guarded || hit.deflected);
            hit.damage = damage;
            let guard = hit.guarded;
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
            if !trade
                && !guard
                && let Action::Strike(id) = self.actors[i].action
                && let Some(kind) = self.hit_throw(i, self.actors[i].style.strikes[id].row)
            {
                capture = Some((i, kind, damage));
            }
            let defender = &mut self.actors[1 - i];

            if !guard {
                if self.training && i == 0 {
                    self.last_damage = single;
                    self.last_percent = percent;
                    self.combo_damage = if defender.action == Action::Hurt { self.combo_damage.saturating_add(damage) } else { damage };
                }
                defender.life = (defender.life - damage).max(0);
            }
            if capture.is_none() || defender.life == 0 {
                defender.receive(blow, away, -hit.toward_attacker, guard, counter);
                defender.carry_damage(remainder);
            }
            self.freeze = self.freeze.max(if guard { 3 } else { 5 });
            self.impacts[1 - i] = Some(hit);
        }
        for (i, p) in self.actors.iter_mut().enumerate() {
            match self.arena.constrain(previous[i], &mut p.position) {
                Some(height) => p.elevation = height,
                // Practice stops at an open edge. Healing here would erase
                // earlier hits while a juggle is still in progress.
                None if self.training => p.position = previous[i],
                None => {
                    self.ring_out[i] = true;
                    p.life = 0;
                }
            }
            if self.training && (p.life <= 0 || (self.time.is_multiple_of(240) && p.action == Action::Idle)) {
                p.life = LIFE;
            }
        }
        if let Some((i, kind, damage)) = capture
            && self.actors.iter().all(|p| p.life > 0)
        {
            // A capture can follow a launch or a grounded hit. Keep the
            // opening damage in the Practice total through the paired hits.
            let total = if self.training && i == 0 { self.combo_damage } else { damage };
            self.start_pair(i, kind, 0, total);
        } else {
            self.try_grab(input, &last);
        }
    }
    fn finish_tick(&mut self) {
        if self.training && self.pair.is_none() {
            for actor in &mut self.actors {
                if actor.life == 0 {
                    actor.life = LIFE;
                }
            }
        }
        if !self.training && (self.time >= self.time_limit() || self.actors.iter().any(|p| p.life == 0)) {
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
