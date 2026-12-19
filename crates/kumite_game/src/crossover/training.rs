//! Cross-fight Training: a free fight with no clock, no rounds and no knockouts. Hits land and play their own
//! game's reactions; the health they take shows through a combo and refills once the fighter has recovered, and a
//! hit or throw that would knock a fighter out refills it first. A ring-out puts both fighters back where the round
//! starts, as the reset does.
use super::{Fighter, Match, Phase};
use crate::virtua_fighter::vf4;

/// Frames a fighter stands untouched (on its feet, not thrown) before its health refills.
pub const REFILL_FRAMES: u32 = 60;
/// Below this much health (basis points) a fighter refills before a throw can start on it.
const THROW_RESERVE: i32 = 6000;

/// Training's state, kept with the round (rollback-safe, though Training is offline only).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Training {
    /// Per seat: frames since it last took a hit, was down, in the air or held in a throw.
    pub calm: [u32; 2],
    /// A ring-out happened: the next step resets the fighters instead of moving them.
    pub reset: bool,
}

impl Fighter {
    /// Full health again, in whichever place this fighter's game keeps it.
    pub(super) fn restore_health(&mut self) {
        match self {
            Self::Tekken(_, g) => {
                let f = &mut g.fight.fighters[0];
                f.health = f.max_health;
            }
            Self::Tekken4(t) => t.fight.p[0].health = kumite_sim::t4::HEALTH,
            Self::Virtua(v) => v.fight.f[0].hp = vf4::fight::MAX_HP,
            Self::Doa(d, _) => d.health = 10000,
            Self::Soul(b) => b.restore_health(),
            Self::Soul1(b) => b.health = crate::soulcalibur1::guest::HEALTH,
            Self::Tobal(b) => b.restore_health(),
            Self::Psx(b) => b.restore_health(),
            Self::BloodyRoar(b) => b.restore_health(),
        }
    }
}

impl Match {
    /// Turns Training on or off. On, the clock stops, no round ends and the fight starts without the entrances.
    pub fn set_training(&mut self, on: bool) {
        self.state.training = on.then(Training::default);
    }

    pub fn training(&self) -> bool {
        self.state.training.is_some()
    }

    /// Both fighters back at their round-start places, facing each other at full health, and fighting at once (no
    /// round call). Does nothing outside Training.
    pub fn training_reset(&mut self) {
        if self.state.training.is_none() {
            return;
        }
        self.state.wins = [0; 2];
        self.reset_round();
        self.state.phase = Phase::Fight;
        self.state.phase_frame = 0;
        self.state.training = Some(Training::default());
    }

    fn heal(&mut self, seat: usize) {
        self.fighters[seat].restore_health();
        self.state.views[seat] = self.fighters[seat].view();
    }

    /// Before this step's hits reach their victims: a hit that would knock its victim out refills the victim first.
    pub(super) fn training_before_hits(&mut self) {
        let Some(t) = &mut self.state.training else { return };
        let mut lethal = [false; 2];
        for h in &self.state.hits {
            let victim = 1 - h.attacker;
            t.calm[victim] = 0;
            let damage = if h.counter { h.attack.damage.max(h.attack.counter_damage) } else { h.attack.damage };
            lethal[victim] |= !h.blocked && self.state.views[victim].health - damage <= 0;
        }
        for (seat, _) in lethal.iter().enumerate().filter(|(_, l)| **l) {
            self.heal(seat);
        }
    }

    /// As a throw or hold starts: a fighter low on health refills, so the throw cannot knock it out.
    pub(super) fn training_before_pair(&mut self) {
        if self.state.training.is_none() {
            return;
        }
        for seat in 0..2 {
            if self.state.views[seat].health < THROW_RESERVE {
                self.heal(seat);
            }
        }
    }

    /// After a fighting step: count each fighter's calm frames, and refill one that has recovered.
    pub(super) fn training_after_step(&mut self) {
        let held = self.state.pair.is_some();
        let Some(t) = &mut self.state.training else { return };
        let mut refill = [false; 2];
        for (seat, view) in self.state.views.iter().enumerate() {
            if held || view.down || view.air {
                t.calm[seat] = 0;
                continue;
            }
            t.calm[seat] = t.calm[seat].saturating_add(1);
            refill[seat] = t.calm[seat] >= REFILL_FRAMES && view.health < 10000;
        }
        for (seat, _) in refill.iter().enumerate().filter(|(_, r)| **r) {
            self.heal(seat);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crossover::br3::tests::{performer, set_health};
    use glam::Vec3;
    use kumite_sim::input::Pad;

    fn health(m: &mut Match, seat: usize, h: i32) {
        let Fighter::BloodyRoar(b) = &mut m.fighters[seat] else { unreachable!() };
        set_health(b, h);
        m.refresh();
        // as a hit would: the fighter's calm starts again
        if let Some(t) = m.state.training.as_mut() {
            t.calm[seat] = 0;
        }
    }

    fn training() -> Match {
        let mut m = Match::new([Fighter::BloodyRoar(Box::new(performer("BAK"))), Fighter::BloodyRoar(Box::new(performer("ALI")))], None, false);
        m.set_training(true);
        m.reset_round();
        m.training_reset();
        m
    }

    #[test]
    fn no_clock_no_knockout_and_health_refills_after_recovery() {
        let mut m = training();
        assert_eq!(m.phase, Phase::Fight);
        let clock = m.clock;
        health(&mut m, 1, 0);
        m.step_pads([Pad::default(); 2]);
        assert_eq!((m.phase, m.clock, m.wins), (Phase::Fight, clock, [0, 0]));
        health(&mut m, 1, 4000);
        for _ in 0..REFILL_FRAMES - 2 {
            m.step_pads([Pad::default(); 2]);
        }
        assert_eq!(m.views[1].health, 4000);
        m.step_pads([Pad::default(); 2]);
        m.step_pads([Pad::default(); 2]);
        assert_eq!(m.views[1].health, 10000);
        assert_eq!(m.phase, Phase::Fight);
    }

    #[test]
    fn reset_and_ring_out_put_both_fighters_back_at_the_start() {
        let mut m = training();
        let spawn = m.spawn;
        m.shift(0, Vec3::new(1.5, 0., 0.7));
        health(&mut m, 0, 2500);
        m.award_ringout(0);
        assert_eq!((m.phase, m.wins, m.ring_out), (Phase::Fight, [0, 0], None));
        m.step_pads([Pad::default(); 2]);
        assert_eq!(m.phase, Phase::Fight);
        assert!(m.fighters[0].position().with_y(0.).distance(spawn[0].with_y(0.)) < 1e-4);
        assert_eq!(m.views[0].health, 10000);
        m.shift(1, Vec3::new(-0.4, 0., 0.2));
        m.training_reset();
        assert!(m.fighters[1].position().with_y(0.).distance(spawn[1].with_y(0.)) < 1e-4);
    }

    fn hit(damage: i32, blocked: bool) -> super::super::Contact {
        use kumite_sim::crossover::{Attack, Level};
        let attack = Attack {
            name: "test".into(),
            level: Level::Mid,
            damage,
            native_damage: damage,
            impulses: None,
            turn: None,
            limb: 0,
            kick: None,
            stun: 0,
            knockdown: false,
            counter_knockdown: false,
            rise: None,
            counter_stun: 0,
            guard_stun: 0,
            counter_damage: damage,
            unblockable: false,
            volumes: vec![],
        };
        super::super::Contact { attacker: 0, blocked, counter: false, point: Vec3::ZERO, attack }
    }

    #[test]
    fn a_knockout_blow_refills_its_victim_first() {
        let mut m = training();
        health(&mut m, 1, 1500);
        m.state.hits = vec![hit(1000, false)];
        m.training_before_hits();
        assert_eq!(m.views[1].health, 1500, "a blow that leaves health keeps the combo's damage");
        m.state.hits = vec![hit(2000, true)];
        m.training_before_hits();
        assert_eq!(m.views[1].health, 1500, "a guarded blow does no damage");
        m.state.hits = vec![hit(2000, false)];
        m.training_before_hits();
        assert_eq!(m.views[1].health, 10000);
        assert_eq!(m.state.training.map(|t| t.calm[1]), Some(0));
    }

    #[test]
    fn a_normal_match_is_untouched() {
        let mut m = Match::new([Fighter::BloodyRoar(Box::new(performer("BAK"))), Fighter::BloodyRoar(Box::new(performer("ALI")))], None, false);
        assert!(!m.training());
        let before = m.phase;
        m.training_reset();
        assert_eq!(m.phase, before);
    }
}
