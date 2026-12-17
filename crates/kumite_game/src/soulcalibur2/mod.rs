//! Standalone Soulcalibur II prototype. The first three strike bindings per
//! style are provisional. Timings and model transforms come from the pack.
mod arena;
pub mod data;
use anyhow::Result;
use data::{Animation, Frame, Style};
use glam::Vec3;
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
    prev: Option<Frame>,
    landed: bool,
    buttons: u8,
    queue: Option<(usize, usize)>,
}
impl Actor {
    fn new(root: &Path, slot: usize, seed: usize) -> Result<Self> {
        // Neither mimic owns a standard attack bank. Cycle matching weapons
        // and commands together. The original random selection is unresolved.
        let mut other_styles = std::collections::VecDeque::new();
        let style = if matches!(slot, 18 | 19) {
            for advance in [7, 13] {
                other_styles.push_back(Style::load(root, (seed + advance) % 18)?);
            }
            Style::load(root, seed % 18)?
        } else {
            Style::load(root, slot)?
        };
        Ok(Self { slot, style, other_styles, action: Action::Idle, frame: 0, life: LIFE, position: Vec3::ZERO, elevation: 0., yaw: 0., prev: None, landed: false, buttons: 0, queue: None })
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
        }
    }
    pub fn pose(&self) -> Frame {
        let clip = self.clip();
        let f = clip.sample(self.frame.min(clip.ticks - 1));
        if let Some(prev) = &self.prev
            && self.frame < 5
        {
            prev.blend(&f, (self.frame + 1) as f32 / 5.)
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
        self.landed = false;
    }
    fn active(&self) -> Option<usize> {
        if let Action::Strike(i) = self.action {
            let hit = &self.style.strikes[i];
            if !self.landed && (hit.start..=hit.end).contains(&(self.frame + 1)) {
                return Some(i);
            }
        }
        None
    }
    fn step(&mut self, input: Pad, direction: Vec3) {
        let press = input.buttons & !self.buttons;
        self.buttons = input.buttons;
        let walking = (i32::from(input.right) - i32::from(input.left)) as f32 * direction.x.signum();
        let sidestep = (i32::from(input.down) - i32::from(input.up)) as f32;
        let guard = input.buttons & 8 != 0;
        if self.queue.is_some_and(|(_, age)| age > 7) {
            self.queue = None;
        }
        if let Some((_, age)) = &mut self.queue {
            *age += 1
        }
        if press & 7 != 0 && !guard {
            let button = (press & 7).trailing_zeros() as usize;
            let offset = if input.down {
                6
            } else if walking > 0. {
                3
            } else {
                0
            };
            self.queue = Some(((button + offset).min(self.style.strikes.len() - 1), 0));
        }
        self.frame += 1;
        let locked = match self.action {
            Action::Strike(i) => self.frame < self.style.strikes[i].duration,
            Action::Hurt => self.frame < self.style.impact.ticks,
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
        if matches!(self.action, Action::Advance | Action::Retreat | Action::Strike(_)) {
            self.position += direction * motion.z.clamp(-0.3, 0.3) + side * motion.x.clamp(-0.3, 0.3);
        }
    }
}

pub struct Fight {
    pub actors: [Actor; 2],
    pub time: usize,
    pub freeze: u8,
    pub flash: Option<(usize, bool, u8)>,
    pub result: Option<usize>,
    pub wins: [u8; 2],
    pub round: u8,
    pub training: bool,
    pub last_damage: i32,
    pub combo_damage: i32,
    pub finished: usize,
    arena: arena::Arena,
    pub ring_out: [bool; 2],
    seed: u32,
}
impl Fight {
    pub fn load(root: &Path, picks: [usize; 2]) -> Result<Self> {
        Self::on_stage(root, picks, STAGES[0])
    }
    pub fn on_stage(root: &Path, picks: [usize; 2], stage: usize) -> Result<Self> {
        anyhow::ensure!(STAGES.contains(&stage), "unknown arena record");
        let mut this = Self {
            actors: [Actor::new(root, picks[0], stage + picks[1] % 18)?, Actor::new(root, picks[1], stage + 3 + picks[0] % 18)?],
            time: 0,
            freeze: 0,
            flash: None,
            result: None,
            wins: [0; 2],
            round: 1,
            training: false,
            last_damage: 0,
            combo_damage: 0,
            finished: 0,
            arena: arena::Arena::load(root, stage)?,
            ring_out: [false; 2],
            seed: 0x534332,
        };
        this.reset();
        Ok(this)
    }
    pub fn reset(&mut self) {
        self.time = 0;
        self.last_damage = 0;
        self.combo_damage = 0;
        self.flash = None;
        self.result = None;
        self.freeze = 0;
        self.finished = 0;
        self.ring_out = [false; 2];
        let spacing = self.arena.start_x();
        for (i, p) in self.actors.iter_mut().enumerate() {
            p.position = Vec3::X * if i == 0 { -spacing } else { spacing };
            p.elevation = self.arena.height(p.position).unwrap_or(0.);
            p.yaw = if i == 0 { 1. } else { -1. } * std::f32::consts::FRAC_PI_2;
            p.life = LIFE;
            p.action = Action::Idle;
            p.frame = 0;
            p.prev = None;
            p.buttons = 0;
            p.queue = None;
            p.landed = false;
        }
    }
    pub fn cpu(&mut self, i: usize) -> Pad {
        let p = &self.actors[i];
        let other = &self.actors[1 - i];
        let v = other.position - p.position;
        let mut pad = Pad::default();
        let distance = v.length();
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let coin = self.seed >> 16;
        if matches!(other.action, Action::Strike(_)) && distance < 2.3 && (self.time / 26 + i).is_multiple_of(4) {
            pad.buttons = 8
        } else if distance > 1.35 {
            pad.right = v.x >= 0.;
            pad.left = !pad.right;
            pad.up = v.x.abs() < 0.4;
        } else if coin.is_multiple_of(11) {
            pad.buttons = 1 << (coin / 11 % 3);
            pad.down = coin.is_multiple_of(5);
            if coin.is_multiple_of(3) {
                pad.right = v.x >= 0.;
                pad.left = !pad.right
            }
        }
        pad
    }
    pub fn step(&mut self, input: [Pad; 2]) {
        if self.result.is_some() {
            self.finished += 1;
            if self.finished == 108 && !self.wins.contains(&2) {
                self.round = self.round.saturating_add(1);
                for p in &mut self.actors {
                    p.advance_style();
                }
                self.reset()
            }
            return;
        }
        if let Some((id, g, n)) = self.flash {
            self.flash = if n > 1 { Some((id, g, n - 1)) } else { None }
        }
        if self.freeze > 0 {
            self.freeze -= 1;
            return;
        }
        self.time += 1;
        let previous = self.actors.each_ref().map(|a| a.position);
        let direction = (self.actors[1].position - self.actors[0].position).try_normalize().unwrap_or(Vec3::X);
        for (i, p) in self.actors.iter_mut().enumerate() {
            p.step(input[i], if i == 0 { direction } else { -direction });
        }
        let delta = self.actors[1].position - self.actors[0].position;
        let distance = delta.length();
        if distance < 0.65 {
            let push = direction * (0.65 - delta.dot(direction)) * 0.5;
            self.actors[0].position -= push;
            self.actors[1].position += push;
        }
        let mut contacts = [None; 2];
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
                if distance <= reach && forward.dot(to) > distance * 0.50 {
                    let guard = matches!(self.actors[1 - i].action, Action::Guard | Action::Crouch);
                    contacts[i] = Some((hit.damage, guard));
                }
            }
        }
        for (i, contact) in contacts.into_iter().enumerate() {
            let Some((damage, guard)) = contact else { continue };
            self.actors[i].landed = true;
            let defender = &mut self.actors[1 - i];
            defender.position += direction * (if i == 0 { 1. } else { -1. }) * if guard { 0.08 } else { 0.23 };
            if !guard {
                if self.training && i == 0 {
                    self.last_damage = damage;
                    self.combo_damage = if defender.action == Action::Hurt { self.combo_damage.saturating_add(damage) } else { damage };
                }
                defender.life = (defender.life - damage).max(0);
                defender.set(Action::Hurt);
                defender.frame = 0;
            }
            self.freeze = if guard { 3 } else { 5 };
            self.flash = Some((1 - i, guard, 10));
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
            fight.actors[0].position = -Vec3::X * 0.5;
            fight.actors[1].position = Vec3::X * 0.5;
            for tick in 0..120 {
                let mut input = [Pad::default(), Pad::default()];
                input[0].buttons = if tick == 0 { 1 } else { 0 };
                if guard {
                    input[1].buttons = 8;
                }
                fight.step(input);
            }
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
