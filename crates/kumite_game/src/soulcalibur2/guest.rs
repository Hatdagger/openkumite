//! Adapt the disc controller to the common match. Coordinates are metres.
use super::{collision::Pose, Action, Actor, Pad, Vec3, LIFE};
use crate::crossover::Phase;
use anyhow::Result;
use kumite_sim::crossover::{Attack, Contact, Level, Sweep, View};
use std::{path::Path, sync::Arc};

#[derive(Clone)]
pub struct Guest {
    pub actor: Actor,
    start: Arc<Actor>,
    previous: Option<Pose>,
    pub tick: u32,
    health: i32,
    hold: Option<Box<super::Fight>>,
    victim_health: i32,
}
fn controller(mut pad: Pad) -> Pad {
    // Common guard, punch, kick and fourth map to G, A, K and B.
    pad.buttons = (pad.buttons & 1) << 3 | (pad.buttons & 2) >> 1 | pad.buttons & 4 | (pad.buttons & 8) >> 2;
    pad
}
impl Guest {
    pub fn load(root: &Path, slot: usize) -> Result<Self> {
        let actor = Actor::new(root, slot, slot + 3, 0)?;
        Ok(Self { start: Arc::new(actor.clone()), actor, previous: None, tick: 0, health: 10000, hold: None, victim_health: 0 })
    }
    pub fn position(&self) -> Vec3 {
        self.actor.position.with_y(self.actor.elevation)
    }
    pub fn shift(&mut self, d: Vec3) {
        if let Some(f) = &mut self.hold {
            f.shift_pair(d);
        }
        self.actor.position += d.with_y(0.);
        self.actor.elevation += d.y;
    }
    pub fn pose(&mut self, at: Vec3, forward: Vec3, winner: bool) -> u32 {
        self.hold = None;
        self.previous = None;
        let actor = &mut self.actor;
        actor.position = at.with_y(0.);
        actor.elevation = at.y;
        actor.yaw = forward.x.atan2(forward.z);
        actor.paired = None;
        actor.set(Action::Idle);
        actor.frame = 0;
        self.tick = 0;
        let clips = if winner { &actor.style.victories } else { &actor.style.entrances };
        clips.first().map_or(60, |c| c.ticks as u32)
    }
    /// Remaining health in basis points (a tag or team battle's carried health).
    pub fn set_health(&mut self, health: i32) {
        self.health = health;
    }
    /// Cross-fight Training: full health again.
    pub fn restore_health(&mut self) {
        self.health = 10000;
    }
    pub fn reset(&mut self, at: Vec3, other: Vec3) {
        self.actor = self.start.as_ref().clone();
        self.health = 10000;
        self.pose(at, other - at, false);
    }
    pub fn matrices(&self) -> Vec<glam::Mat4> {
        self.actor.pose().joint_matrices(&self.actor.style.rig, self.actor.world()).unwrap_or_default()
    }
    pub fn grab(&self, other: &View) -> Option<kumite_sim::crossover::Grab> {
        let p = &self.actor;
        let Action::Reach(id) = p.action else {
            return None;
        };
        let action = &p.style.throws[id];
        if !action.active.contains(&p.frame) || (other.position - self.position()).dot(Vec3::new(p.yaw.sin(), 0., p.yaw.cos())) <= 0. {
            return None;
        }
        let volumes = Pose::sample(p, true)?.volumes(p, self.previous.as_ref(), Some(action.mask));
        Some(kumite_sim::crossover::Grab { low: action.low, name: format!("sc2_grab_{}_{}", p.style.owner, action.start), volumes })
    }
    pub fn begin_grab(&mut self, v: &View) {
        let Action::Reach(id) = self.actor.action else {
            return;
        };
        let mut target = self.start.as_ref().clone();
        target.position = v.position.with_y(0.);
        target.elevation = v.position.y;
        target.yaw = v.forward.x.atan2(v.forward.z);
        let side = super::reaction::direction(target.yaw, target.position - self.actor.position);
        let mut f = super::Fight::from_actors([self.actor.clone(), target], Default::default());
        self.victim_health = v.health;
        f.begin_guest_grab(id, side);
        self.actor.clone_from(&f.actors[0]);
        self.hold = Some(Box::new(f));
    }
    pub fn step_grab(&mut self, pad: Pad, escape: Pad) -> bool {
        let Some(f) = &mut self.hold else {
            return true;
        };
        self.tick = self.tick.wrapping_add(1);
        f.advance_pair([controller(pad), escape]);
        self.actor.clone_from(&f.actors[0]);
        f.pair.is_none()
    }
    pub fn victim(&self) -> View {
        let Some(f) = &self.hold else { return View::default() };
        let p = &f.actors[1];
        View {
            health: (self.victim_health - (LIFE - p.life) * 10000 / LIFE).max(0),
            position: p.position.with_y(p.elevation),
            forward: Vec3::new(p.yaw.sin(), 0., p.yaw.cos()),
            down: p.downed() || p.pose().pose.root.y < 0.45,
            head: self.partner_pose().get(3).map(|m| m.w_axis.truncate()),
            ..View::default()
        }
    }
    pub fn partner_pose(&self) -> Vec<glam::Mat4> {
        let Some(f) = &self.hold else { return vec![] };
        let p = &f.actors[1];
        p.pose().joint_matrices(&p.style.rig, p.world()).unwrap_or_default()
    }
    pub fn step(&mut self, pad: Pad, other: &View, axis: Vec3, phase: Phase) {
        self.hold = None;
        self.tick = self.tick.wrapping_add(1);
        let p = &mut self.actor;
        self.previous = Pose::sample(p, true);
        if matches!(phase, Phase::Intro | Phase::Result) {
            let clips = if phase == Phase::Result { &p.style.victories } else { &p.style.entrances };
            p.paired = clips.first().map(|clip| clip.sample((self.tick as usize).min(clip.ticks - 1)));
            return;
        }
        p.paired = None;
        if phase == Phase::Ready {
            p.frame = (p.frame + 1) % p.style.idle.ticks;
            return;
        }
        if self.health == 0 {
            if p.action != Action::Down {
                p.knockout();
                p.frame += 1;
                p.step_response(Pad::default());
            }
            return;
        }
        let pad = controller(pad);
        let d = other.position.with_y(0.) - p.position;
        let direction = d.try_normalize().unwrap_or(Vec3::X);
        p.step_relative(pad, direction, (d.length() * 1000.) as u16, direction.dot(axis), other.down);
        p.sample_swing();
    }
    pub fn body(&self) -> Vec<Sweep> {
        if self.actor.airborne() || self.actor.downed() {
            return vec![];
        }
        let at = self.position() + Vec3::Y * 0.82;
        vec![Sweep { from: at, to: at, radius: 0.325 }]
    }
    pub fn free(&self) -> bool {
        self.actor.action.free()
    }
    pub fn view(&self) -> View {
        let p = &self.actor;
        let pose = Pose::sample(p, true);
        let sweep = |mask| pose.as_ref().map_or_else(Vec::new, |now| now.volumes(p, self.previous.as_ref(), mask));
        let mut v = View {
            position: self.position(),
            forward: Vec3::new(p.yaw.sin(), 0., p.yaw.cos()),
            health: self.health,
            guard: matches!(p.action, Action::Guard | Action::Crouch),
            crouch: p.action == Action::Crouch,
            down: self.health == 0 || p.downed(),
            air: p.airborne(),
            attacking: matches!(p.action, Action::Strike(_)),
            hurt: sweep(None),
            head: self.matrices().get(3).map(|m| m.w_axis.truncate()),
            ..Default::default()
        };
        if let Action::Strike(i) = p.action {
            let a = &p.style.strikes[i];
            if p.landed || a.damage == 0 || p.frame > a.end {
                return v;
            }
            let damage = a.damage * 10000 / LIFE;
            let attack = Attack {
                name: self.motion(),
                damage,
                native_damage: a.damage,
                level: match a.level {
                    super::data::Level::High => Level::High,
                    super::data::Level::Low => Level::Low,
                    _ => Level::Mid,
                },
                knockdown: a.blow.knocks_down(false, p),
                counter_knockdown: a.blow.knocks_down(true, p),
                impulses: None,
                turn: None,
                limb: 0,
                kick: None,
                stun: 14,
                counter_stun: 18,
                rise: None,
                guard_stun: 5,
                counter_damage: damage,
                unblockable: false,
                volumes: if p.active().is_some() { sweep(Some(a.mask)) } else { vec![] },
            };
            if p.frame < a.start {
                v.windup = Some((attack, (a.start - p.frame) as u32));
            } else if !attack.volumes.is_empty() {
                v.attack = Some(attack);
            }
        }
        v
    }
    pub fn motion(&self) -> String {
        match self.actor.action {
            Action::Strike(i) => format!("sc2_{}_{}", self.actor.style.owner, self.actor.style.strikes[i].row),
            action => format!("sc2_{action:?}"),
        }
    }
    pub fn connected(&mut self, _: &Contact) {
        self.actor.landed = true;
    }
    pub fn hit(&mut self, h: &Contact, source: &View) {
        let away = (self.position() - source.position).with_y(0.).normalize_or_zero();
        self.shift(away * if h.blocked { 0.09 } else { 0.22 });
        if !h.blocked {
            self.health = (self.health - h.attack.damage).max(0);
            self.actor.foreign_hit(self.health == 0 || h.attack.knockdown || h.counter && h.attack.counter_knockdown);
        }
    }
    pub fn release(&mut self, v: &View) {
        self.pose(v.position, v.forward, false);
        self.health = v.health;
        self.actor.foreign_hit(v.down);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a US export in OK_SC2"]
    fn crossover_low_throws_require_a_crouching_target() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut target = Guest::load(&root, 2)?;
        for slot in [11, 22] {
            let mut fighter = Guest::load(&root, slot)?;
            for axis in [Vec3::X, Vec3::NEG_X] {
                fighter.reset(-axis * 0.4, axis * 0.4);
                target.reset(axis * 0.4, -axis * 0.4);
                let standing = target.view();
                let mut connected = false;
                for tick in 0..45 {
                    target.step(Pad { buttons: 1, down: true, ..Default::default() }, &fighter.view(), Vec3::X, Phase::Fight);
                    let crouched = target.view();
                    let input = Pad { buttons: if tick == 0 { 3 } else { 0 }, down: tick == 0, left: tick == 0 && axis.x < 0., right: tick == 0 && axis.x > 0., ..Default::default() };
                    fighter.step(input, &crouched, Vec3::X, Phase::Fight);
                    // This two-guest fixture has no arena. Give the lunge
                    // the same minimum spacing as a Cross-fight match.
                    let gap = (target.position() - fighter.position()).dot(axis);
                    if gap < 0.72 {
                        let offset = axis * ((0.72 - gap) * 0.5);
                        fighter.shift(-offset);
                        target.shift(offset);
                    }
                    let crouched = target.view();
                    if let Some(grab) = fighter.grab(&crouched) {
                        assert!(grab.low && !grab.touches(&standing));
                        if grab.touches(&crouched) {
                            fighter.begin_grab(&crouched);
                            connected = true;
                            break;
                        }
                    }
                }
                assert!(connected, "slot {slot} facing {axis}");
            }
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires a US export in OK_SC2"]
    fn crossover_throw_uses_paired_motion_damage_and_escape() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut g = Guest::load(&root, 0)?;
        let mut other = Guest::load(&root, 2)?;
        let start = Vec3::new(-0.45, 1.5, 0.);
        let end = Vec3::new(0.45, 1.5, 0.);
        g.reset(start, end);
        other.reset(end, start);
        let victim = other.view();
        for n in 0..60 {
            g.step(Pad { buttons: if n == 0 { 3 } else { 0 }, ..Pad::default() }, &victim, Vec3::X, Phase::Fight);
            if g.grab(&victim).is_some_and(|grab| grab.touches(&victim)) {
                g.begin_grab(&victim);
                break;
            }
        }
        assert!(g.hold.is_some());
        let mut escaped = g.clone();
        assert!(escaped.step_grab(Pad::default(), Pad { buttons: 1, ..Pad::default() }));
        assert_eq!(escaped.victim().health, 10000);
        let mut played = false;
        for n in 0..600 {
            if n == 4 {
                g.shift(Vec3::Z * 0.7);
            }
            if g.step_grab(Pad::default(), Pad::default()) {
                played = true;
                break;
            }
            assert!(g.partner_pose().iter().all(|m| m.is_finite()));
            assert_eq!(g.victim().position.y, start.y);
        }
        assert!(played && g.victim().health < 10000);
        assert_eq!(g.view().health, 10000);
        Ok(())
    }
}
