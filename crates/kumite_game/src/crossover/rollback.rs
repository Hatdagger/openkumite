//! A checkpoint belongs to one loaded lineup. Restoration mutates the current
//! controllers, keeping assets, GPU handles and the host window alive.
use super::*;
use crate::bloody_roar::fight::sim;
enum Controller {
    Tekken(Box<Game>),
    Tekken4(Box<tekken::t4::T4Fight>),
    Virtua(Box<Fight>, f32),
    Doa(Box<doa2::action::crossover::Cross>),
    Beast(Box<br3::Checkpoint>),
    Soul(Box<crate::soulcalibur2::guest::Guest>),
    Tobal(Box<crate::tobal2::fight::guest::Guest>),
    Soul1(Box<crate::soulcalibur1::guest::Guest>),
    Psx(Box<sim::Match>, psx::Place),
}
pub struct Checkpoint {
    common: RoundState,
    controllers: [Controller; 2],
    arena: Option<Box<Fight>>,
}
impl Fighter {
    fn checkpoint(&self) -> Controller {
        match self {
            Self::Tekken(_, g) => Controller::Tekken(g.clone()),
            Self::Tekken4(t) => Controller::Tekken4(t.clone()),
            Self::Virtua(v) => Controller::Virtua(Box::new(v.fight.clone()), v.setup.stage.floor_y),
            Self::Doa(d, _) => Controller::Doa(d.clone()),
            Self::BloodyRoar(b) => Controller::Beast(Box::new(b.checkpoint())),
            Self::Soul(p) => Controller::Soul(p.clone()),
            Self::Tobal(p) => Controller::Tobal(p.clone()),
            Self::Soul1(p) => Controller::Soul1(p.clone()),
            Self::Psx(p) => Controller::Psx(p.sim.clone(), p.place),
        }
    }
    fn rewind(&mut self, s: &Controller) {
        match (self, s) {
            (Self::Tekken(_, g), Controller::Tekken(t)) => g.clone_from(t),
            (Self::Tekken4(g), Controller::Tekken4(t)) => g.clone_from(t),
            (Self::Virtua(g), Controller::Virtua(t, floor)) => {
                g.fight.clone_from(t);
                g.setup.stage.floor_y = *floor;
            }
            (Self::Doa(g, _), Controller::Doa(t)) => g.clone_from(t),
            (Self::BloodyRoar(g), Controller::Beast(t)) => g.rewind(t),
            (Self::Soul(g), Controller::Soul(t)) => g.clone_from(t),
            (Self::Tobal(g), Controller::Tobal(t)) => g.clone_from(t),
            (Self::Soul1(g), Controller::Soul1(t)) => g.clone_from(t),
            (Self::Psx(g), Controller::Psx(t, p)) => {
                g.sim.clone_from(t);
                g.place = *p;
            }
            _ => unreachable!("a checkpoint cannot change games"),
        }
    }
}
impl Match {
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint { common: self.state.clone(), controllers: self.fighters.each_ref().map(Fighter::checkpoint), arena: self.arena_vf.as_ref().map(|v| Box::new(v.fight.clone())) }
    }
    pub fn rewind(&mut self, s: &Checkpoint) {
        self.state.clone_from(&s.common);
        for (f, c) in self.fighters.iter_mut().zip(&s.controllers) {
            f.rewind(c);
        }
        if let (Some(v), Some(f)) = (&mut self.arena_vf, &s.arena) {
            v.fight.clone_from(f);
        }
    }
    /// Stable across process boundaries. Hash gameplay observations, using
    /// the ordered lineup and rules as the seed. No renderer or wall time.
    pub fn checksum(&self, seed: u64) -> u64 {
        let mut hash = seed;
        let mut add = |v: u64| hash = (hash ^ v).wrapping_mul(0x100000001b3);
        add(self.frame);
        add(self.phase as u64);
        add(self.phase_frame.into());
        add(self.clock.into());
        add(self.grappling().unwrap_or(2) as u64);
        add(self.winner.unwrap_or(2) as u64);
        for (i, v) in self.views.iter().enumerate() {
            for n in [self.wins[i], self.hit_count[i], self.blocked_count[i], self.wall_contacts[i], self.throws[i]] {
                add(n.into());
            }
            add(v.health as u64);
            for b in [v.crouch, v.guard, v.down, v.air, v.attacking, v.invulnerable] {
                add(u64::from(b));
            }
            for p in [v.position, v.forward].into_iter().chain(v.head).chain(v.hurt.iter().map(|v| v.to)) {
                for x in p.to_array() {
                    add(x.to_bits().into());
                }
            }
            for b in self.fighters[i].motion().bytes() {
                add(b.into());
            }
            match &self.fighters[i] {
                Fighter::BloodyRoar(b) => add(b.energy() as u64),
                Fighter::Soul(b) => add(b.tick as u64),
                Fighter::Tobal(b) => add(b.tick as u64),
                Fighter::Soul1(b) => add(b.tick as u64),
                Fighter::Psx(b) => add(b.gauge() as u64),
                _ => {}
            }
        }
        if let Some(fences) = self.fences() {
            for f in fences {
                add(f.into());
            }
        }
        hash
    }
}
