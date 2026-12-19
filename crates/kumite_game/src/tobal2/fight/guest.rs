//! One native Tobal controller for the shared match, in metre coordinates.
use super::*;
use crate::crossover::Phase as Round;
use glam::Mat4;
use kumite_sim::crossover::{Attack, Contact, Level, Sweep, View};
use std::sync::Arc;
pub const UNIT: f32 = 0.001;
fn flat(p: Vec3) -> Vec2 {
    Vec2::new(p.x, p.z)
}
fn world(p: Vec2) -> Vec3 {
    Vec3::new(p.x, 0., p.y)
}

#[derive(Clone)]
pub struct Guest {
    pub actor: Fighter,
    start: Arc<Fighter>,
    pub dimensions: Arc<Dimensions>,
    pub y: f32,
    health: i32,
    shot: Option<Projectile>,
    previous: [Vec3; 6],
    pub tick: u32,
}
impl Guest {
    pub fn load(root: &Path, pick: Pick) -> Result<Self> {
        let [actor, _] = Fight::matchup(root, [pick, Pick::first(0)])?.players;
        let data = kumite_fs::read(&root.join(format!("parts/{:04}_000.bin", actor.model)))?;
        let (dimensions, _) = Geometry::fighter(&data).context("invalid guest skin")?;
        let mut g = Self { start: Arc::new(actor.clone()), actor, dimensions: Arc::new(dimensions), y: 0., health: 10000, shot: None, previous: [Vec3::ZERO; 6], tick: 0 };
        g.previous = g.points();
        Ok(g)
    }
    pub fn position(&self) -> Vec3 {
        world(self.actor.pos) * UNIT + Vec3::Y * self.y
    }
    pub fn shift(&mut self, d: Vec3) {
        self.actor.pos += flat(d) / UNIT;
        self.y += d.y;
    }
    pub fn pose(&mut self, at: Vec3, forward: Vec3, _winner: bool) {
        self.actor.pos = flat(at) / UNIT;
        self.actor.face = flat(forward).try_normalize().unwrap_or(Vec2::X);
        self.y = at.y;
        self.previous = self.points();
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
        self.tick = 0;
        self.shot = None;
        self.pose(at, other - at, false);
    }
    fn point(&self, v: Vec3) -> Vec3 {
        v * UNIT + Vec3::Y * self.y
    }
    fn points(&self) -> [Vec3; 6] {
        std::array::from_fn(|i| self.point(self.actor.target(i)))
    }
    pub fn matrices(&self) -> Vec<Mat4> {
        let base = Mat4::from_scale_rotation_translation(Vec3::splat(UNIT), glam::Quat::IDENTITY, Vec3::Y * self.y);
        crate::tobal2::rig::solve(&self.actor, &self.dimensions).into_iter().map(|m| base * Mat4::from(m)).collect()
    }
    /// Several Quest rigs (including drones) have no head or ankles.
    /// Their deformed vertex extent is the reliable camera and scale reference.
    pub fn creature_extent(&self) -> Option<(Vec3, Vec3)> {
        let contacts = self.actor.contacts.as_ref()?;
        let bones = self.matrices();
        let mut low = Vec3::splat(f32::INFINITY);
        let mut high = -low;
        for &(i, local) in &contacts.points {
            let v = bones[i].transform_point3(local);
            low = low.min(v);
            high = high.max(v);
        }
        Some((low, high))
    }
    pub fn step(&mut self, mut pad: Pad, other: &View, axis: Vec3, phase: Round) {
        self.tick = self.tick.wrapping_add(1);
        self.previous = self.points();
        if matches!(phase, Round::Intro | Round::Ready | Round::Result) {
            self.actor.preview(self.tick);
            return;
        }
        let a = &mut self.actor;
        a.side = if flat(other.position).dot(flat(axis)) >= (a.pos * UNIT).dot(flat(axis)) { 1. } else { -1. };
        // Shared guard, punch, kick, fourth -> native guard, middle, low, high.
        pad.buttons = (pad.buttons & 1) << 3 | (pad.buttons & 2) >> 1 | pad.buttons & 4 | (pad.buttons & 8) >> 2;
        a.advance(pad, flat(other.position) / UNIT);
        if let Some(p) = &mut self.shot {
            p.pos += p.velocity;
            p.life = p.life.saturating_sub(1);
            if p.life == 0 {
                self.shot = None;
            }
        }
        if a.state == State::Strike
            && !a.connected
            && self.shot.is_none()
            && let Some((at, damage)) = a.library.clips[&a.id].cast
            && a.frame == at
        {
            self.shot = Some(Projectile::cast(a, damage));
        }
    }
    pub fn body(&self) -> Vec<Sweep> {
        let p = self.position() + Vec3::Y * 0.78;
        vec![Sweep { from: p, to: p, radius: self.actor.radius() * UNIT }]
    }
    pub fn free(&self) -> bool {
        matches!(self.actor.state, State::Idle | State::Guard | State::Walk)
    }
    pub fn view(&self) -> View {
        let a = &self.actor;
        let pts = self.points();
        let mut hurt = Vec::new();
        for (i, j, r) in [(0, 3, 0.27), (0, 1, 0.18), (0, 2, 0.18), (3, 4, 0.117), (3, 5, 0.117)] {
            let sample = |k| Sweep { from: self.previous[k], to: pts[k], radius: r };
            hurt.extend(sample(i).along(sample(j)));
        }
        let head = pts[3] + Vec3::Y * 0.17;
        hurt.push(Sweep { from: head, to: head, radius: 0.17 });
        let attack = if let Some(s) = &self.shot {
            Some(self.attack(s.damage, Level::Mid, vec![Sweep { from: self.point(s.pos - s.velocity), to: self.point(s.pos), radius: 0.18 }]))
        } else if a.state == State::Strike && !a.connected && a.pose.phase == Phase::Active && a.library.clips[&a.id].damage > 0 {
            let m = &a.library.clips[&a.id];
            let mut volumes = Vec::new();
            for tip in a.tips() {
                let to = self.point(tip);
                let from = (1..6).find(|&i| to == pts[i]).map_or(to, |i| self.previous[i]);
                volumes.push(Sweep { from, to, radius: 0.095 });
            }
            Some(self.attack(
                m.damage,
                match m.height {
                    2 => Level::Low,
                    0 => Level::High,
                    _ => Level::Mid,
                },
                volumes,
            ))
        } else {
            None
        };
        View {
            position: self.position(),
            forward: world(a.face),
            health: self.health,
            guard: a.state == State::Guard,
            crouch: a.low,
            down: self.health == 0,
            attacking: a.state == State::Strike,
            hurt,
            attack,
            head: Some(head),
            ..Default::default()
        }
    }
    fn attack(&self, n: i32, level: Level, volumes: Vec<Sweep>) -> Attack {
        let damage = (n * 10000 / HEALTH).max(1);
        Attack {
            name: self.motion(),
            level,
            damage,
            native_damage: n,
            impulses: None,
            turn: None,
            limb: 0,
            kick: None,
            stun: 14,
            knockdown: false,
            counter_knockdown: false,
            rise: None,
            counter_stun: 18,
            guard_stun: 5,
            counter_damage: damage * 3 / 2,
            unblockable: false,
            volumes,
        }
    }
    pub fn motion(&self) -> String {
        format!("tobal2_{}_{}", self.actor.pick.slot, self.actor.id)
    }
    pub fn connected(&mut self, h: &Contact) {
        if self.shot.take().is_none() {
            self.actor.connect(h.blocked);
        }
    }
    pub fn hit(&mut self, h: &Contact, source: &View) {
        let d = (self.position() - source.position).with_y(0.).normalize_or_zero();
        self.shift(d * if h.blocked { 0.11 } else { 0.27 });
        if !h.blocked {
            self.health = (self.health - h.attack.damage).max(0);
            self.actor.begin(58, State::Hit);
            self.actor.stun = h.attack.stun.clamp(6, 75) as u8;
        }
    }
    pub fn release(&mut self, v: &View) {
        self.pose(v.position, v.forward, false);
        self.health = v.health;
        self.actor.begin(58, State::Hit);
        self.actor.stun = 12;
    }
}
